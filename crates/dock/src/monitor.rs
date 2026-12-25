//! The stand-in for a monitor, and the dock that puts it where the worker looks for one.

use std::collections::HashSet;
use std::convert::Infallible;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};
use http_body_util::{BodyExt as _, Full};
use hyper::body::Incoming;
use hyper_util::rt::{TokioExecutor, TokioIo};
use prost::Message as _;
use tokio::sync::{mpsc, watch};
use tokio_stream::{Stream, StreamExt as _};
use tonic::body::Body;
use tonic::transport::{Channel, Endpoint, Uri};
use tonic::{Request, Response, Status, Streaming};
use tower::ServiceExt as _;

use crate::MONITORS;
use crate::berth::{Berth, mend};
use crate::proto::vmm::vmm_client::VmmClient;
use crate::proto::vmm::vmm_server::{Vmm, VmmServer};
use crate::proto::vmm::{
    Begun, Busy, CallRequest, Characters, HoldingAnswer, Machine, Saved, Seen, StartRequest,
    TakeRequest, Unread, holding_answer,
};

/// Held by the one ferry that has a dock on this server.
pub const LOCK: &str = "/run/ferry.lock";
/// How often the dock looks for spare monitors the worker has started since.
const LOOKING: Duration = Duration::from_millis(10);
/// How long the worker is given to hand a machine over.
const HANDING: Duration = Duration::from_secs(60);
const MOST: usize = 64 << 20;

const STOPPED: u32 = 0;
const RUNNING: u32 = 1;
const PAUSED: u32 = 2;

/// A channel to a program that listens on the socket at `path`, opened at the first call.
pub fn unix(path: PathBuf) -> Result<Channel> {
    Ok(Endpoint::try_from("http://virtax")?.connect_with_connector_lazy(tower::service_fn(
        move |_: Uri| {
            let path = path.clone();
            async move { tokio::net::UnixStream::connect(path).await.map(TokioIo::new) }
        },
    )))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a machine that was filled is captured as.
#[derive(Clone, Debug)]
pub struct Filled {
    /// The state of its processors and devices.
    pub state: Vec<u8>,
    /// The name and the file of the assets it sees; none for a machine that has none.
    pub assets: Option<(String, PathBuf)>,
}

/// A machine the worker has handed to ferry. It is held until the worker is told to stop it.
#[derive(Clone, Debug)]
pub struct Held {
    /// What the worker calls its memory.
    pub memory: String,
    /// Its disks: the name in the machine, and the volume.
    pub disks: Vec<(String, String)>,
    /// The state it carries on from; none for a machine that starts empty.
    pub state: Option<Vec<u8>>,
}

/// Which machine the dock is for.
#[derive(Clone, PartialEq, Eq)]
enum Ours {
    /// The cluster has been asked for it and has not said its id yet.
    Asked,
    Named(String),
    /// None any more: every machine goes to its monitor.
    Nobody,
}

/// Everything the berths share.
struct Shared {
    ours: watch::Sender<Ours>,
    held: mpsc::UnboundedSender<Held>,
    filled: Mutex<Option<Filled>>,
    /// The monitor that is to get ferry's machine, when ferry is not to hold it itself.
    ready: Mutex<Option<PathBuf>>,
}

/// Ferry's sockets, under the paths of a worker's spare monitors.
pub struct Dock {
    shared: Arc<Shared>,
    held: mpsc::UnboundedReceiver<Held>,
    berths: Arc<Mutex<Vec<(Berth, Arc<Stand>)>>>,
    watching: tokio::task::JoinHandle<()>,
    _alone: File,
}

/// What stands in one berth.
struct Stand {
    shared: Arc<Shared>,
    /// Where the monitor listens that gets what is passed on: the one that was here, or one ferry has started.
    aside: Mutex<PathBuf>,
    /// The machine held here.
    holding: watch::Sender<HoldingAnswer>,
    state: Mutex<Option<Vec<u8>>>,
    /// The machine given here is another's: everything is passed on to the monitor.
    passes: AtomicBool,
    used: AtomicBool,
}

impl Dock {
    /// Opens the dock on this worker. From now on a machine that starts here is asked for by [`Dock::expect`].
    ///
    /// # Errors
    ///
    /// When this is no virtax worker, or its spare monitors do not answer.
    pub async fn open() -> Result<Self> {
        let alone = tokio::task::spawn_blocking(|| -> Result<File> {
            let file = File::create(LOCK).with_context(|| format!("cannot make {LOCK}: ferry runs as root"))?;
            file.lock()?;
            Ok(file)
        })
        .await??;
        let folder = Path::new(MONITORS);
        mend(folder)?;
        let (ours, _) = watch::channel(Ours::Asked);
        let (hand, held) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared { ours, held: hand, filled: Mutex::default(), ready: Mutex::default() });
        let berths = Arc::new(Mutex::new(Vec::new()));
        let mut seen = HashSet::new();
        for _ in 0..500 {
            look(folder, &shared, &berths, &mut seen).await?;
            if !lock(&berths).is_empty() {
                break;
            }
            tokio::time::sleep(LOOKING).await;
        }
        if lock(&berths).is_empty() {
            bail!(
                "this worker keeps no spare monitor waiting, and ferry needs one: is its `spare` set to 0, or is virtax-worker not running?"
            );
        }
        let watching = tokio::spawn({
            let (shared, berths) = (Arc::clone(&shared), Arc::clone(&berths));
            async move {
                loop {
                    tokio::time::sleep(LOOKING).await;
                    let _ = look(Path::new(MONITORS), &shared, &berths, &mut seen).await;
                }
            }
        });
        Ok(Self { shared, held, berths, watching, _alone: alone })
    }

    /// Waits for the worker to hand over the machine `id`, which the cluster has just been asked for.
    ///
    /// # Errors
    ///
    /// When the worker does not hand it over in time.
    pub async fn expect(&mut self, id: &str) -> Result<Held> {
        self.shared.ours.send_replace(Ours::Named(id.to_owned()));
        let held = tokio::time::timeout(HANDING, self.held.recv())
            .await
            .map_err(|_| anyhow!("virtax did not start the machine {id} here within {} s", HANDING.as_secs()))?
            .context("the dock is closed")?;
        // No other machine is ferry's business from here on.
        self.watching.abort();
        self.leave_unused();
        Ok(held)
    }

    /// What the held machine is captured as from now on.
    pub fn fill(&self, filled: Filled) {
        *lock(&self.shared.filled) = Some(filled);
    }

    /// Has the machine this dock is for run by a monitor of virtax's that shows it only what nearly every server has.
    /// Then ask the cluster to start it, and wait with [`Dock::expect`].
    ///
    /// # Errors
    ///
    /// When virtax's monitor does not start.
    pub async fn make_ready(&self) -> Result<()> {
        let (path, like) = lock(&self.berths)
            .first()
            .and_then(|(berth, _)| Some((berth.path.clone(), berth.monitor()?)))
            .context("the spare monitor is gone")?;
        let monitor = tokio::task::spawn_blocking(move || crate::ready::monitor(&path, like)).await??;
        *lock(&self.shared.ready) = Some(monitor);
        Ok(())
    }

    /// Leaves the machine to the monitor that has it, once it runs: the worker finds that one where it looks for it.
    ///
    /// # Errors
    ///
    /// When the monitor's socket cannot be moved into its place.
    pub fn hand_over(&self) -> Result<()> {
        for (berth, stand) in lock(&self.berths).iter_mut() {
            if stand.used.swap(false, Ordering::AcqRel) {
                berth.hand_over(&stand.passes_to())?;
            }
        }
        Ok(())
    }

    /// Gives back every berth but the one that holds the machine.
    fn leave_unused(&self) {
        lock(&self.berths).retain_mut(|(berth, stand)| {
            let used = stand.used.load(Ordering::Acquire);
            if !used {
                berth.give_back();
            }
            // One that passes a machine on goes on doing so until the dock closes.
            used || stand.passes.load(Ordering::Acquire)
        });
    }

    /// Waits until the worker has let the held machine go, once the cluster was told to remove it.
    pub async fn emptied(&self) {
        for _ in 0..500 {
            let ended = lock(&self.berths)
                .iter_mut()
                .filter(|(_, stand)| stand.used.load(Ordering::Acquire))
                .all(|(berth, _)| berth.is_ended());
            if ended {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

impl Drop for Dock {
    fn drop(&mut self) {
        self.watching.abort();
        self.shared.ours.send_replace(Ours::Nobody);
        for (berth, stand) in lock(&self.berths).iter_mut() {
            match stand.used.load(Ordering::Acquire) {
                true => berth.end_monitor(),
                false => berth.give_back(),
            }
        }
    }
}

/// Puts ferry's socket in the place of every spare monitor in `folder` that has none yet.
async fn look(
    folder: &Path,
    shared: &Arc<Shared>,
    berths: &Arc<Mutex<Vec<(Berth, Arc<Stand>)>>>,
    seen: &mut HashSet<PathBuf>,
) -> Result<()> {
    let sockets: Vec<PathBuf> = std::fs::read_dir(folder)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "sock"))
        .filter(|path| !seen.contains(path))
        .collect();
    for path in sockets {
        let mut monitor = VmmClient::new(unix(path.clone())?);
        let asked = tokio::time::timeout(Duration::from_secs(2), monitor.holding(Unread {})).await;
        let Ok(Ok(answer)) = asked else {
            // It does not listen yet, or not any more: it is looked at again.
            continue;
        };
        seen.insert(path.clone());
        if !matches!(answer.into_inner().holding, Some(holding_answer::Holding::Spare(_))) {
            continue;
        }
        let (berth, listener) = Berth::take(&path)?;
        let (holding, _) = watch::channel(spare());
        let stand = Arc::new(Stand {
            shared: Arc::clone(shared),
            aside: Mutex::new(berth.aside.clone()),
            holding,
            state: Mutex::default(),
            passes: AtomicBool::new(false),
            used: AtomicBool::new(false),
        });
        tokio::spawn(serve(listener, Arc::clone(&stand)));
        lock(berths).push((berth, stand));
    }
    Ok(())
}

fn spare() -> HoldingAnswer {
    HoldingAnswer { holding: Some(holding_answer::Holding::Spare(Unread {})) }
}

/// Serves every connection the worker opens to one berth.
async fn serve(listener: std::os::unix::net::UnixListener, stand: Arc<Stand>) {
    let Ok(listener) = tokio::net::UnixListener::from_std(listener) else {
        return;
    };
    while let Ok((stream, _)) = listener.accept().await {
        let stand = Arc::clone(&stand);
        tokio::spawn(async move {
            let monitor = VmmServer::from_arc(Arc::clone(&stand))
                .max_decoding_message_size(MOST)
                .max_encoding_message_size(MOST);
            let answers = hyper::service::service_fn(move |request| {
                answer(Arc::clone(&stand), monitor.clone(), request)
            });
            let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
                .serve_connection(TokioIo::new(stream), answers)
                .await;
        });
    }
}

/// Answers one call: as ferry, or as the monitor that was here once another machine was given to this berth.
async fn answer(
    stand: Arc<Stand>,
    monitor: VmmServer<Stand>,
    request: hyper::Request<Incoming>,
) -> Result<hyper::Response<Body>, Infallible> {
    if stand.passes.load(Ordering::Acquire) {
        return Ok(pass_on(&stand.passes_to(), request.map(Body::new)).await);
    }
    if !request.uri().path().ends_with("/Take") {
        return monitor.oneshot(request.map(Body::new)).await;
    }
    // Which machine this is decides who gets the order, and the monitor must get every byte of it, also what ferry
    // cannot read. So the order is read whole first: five bytes of gRPC's framing, then the message.
    let (head, body) = request.into_parts();
    let Ok(body) = body.collect().await else {
        return Ok(Status::cancelled("the order broke off").into_http());
    };
    let bytes = body.to_bytes();
    let id = TakeRequest::decode(bytes.get(5..).unwrap_or_default())
        .and_then(|order| Machine::decode(&order.machine[..]))
        .map(|machine| machine.id)
        .unwrap_or_default();
    let request = hyper::Request::from_parts(head, Body::new(Full::new(bytes)));
    if stand.is_ours(&id).await {
        let Some(ready) = lock(&stand.shared.ready).take() else {
            return monitor.oneshot(request).await;
        };
        stand.used.store(true, Ordering::Release);
        *lock(&stand.aside) = ready;
        let _ = stand.shared.held.send(Held { memory: String::new(), disks: Vec::new(), state: None });
    }
    stand.passes.store(true, Ordering::Release);
    Ok(pass_on(&stand.passes_to(), request).await)
}

/// Hands a call to the monitor that was here, and its answer back, as they come.
async fn pass_on(aside: &Path, request: hyper::Request<Body>) -> hyper::Response<Body> {
    let passed = async {
        let stream = tokio::net::UnixStream::connect(aside).await?;
        let (mut send, connection) =
            hyper::client::conn::http2::handshake(TokioExecutor::new(), TokioIo::new(stream)).await?;
        tokio::spawn(connection);
        anyhow::Ok(send.send_request(request).await?.map(Body::new))
    };
    passed.await.unwrap_or_else(|error| {
        Status::unavailable(format!("ferry cannot reach the monitor: {error:#}")).into_http()
    })
}

type Answers<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;

/// A stream that says nothing and does not end.
fn silent<T: Send + 'static>() -> Answers<T> {
    Box::pin(tokio_stream::pending())
}

impl Stand {
    fn passes_to(&self) -> PathBuf {
        lock(&self.aside).clone()
    }

    fn busy(&self) -> Result<Busy, Status> {
        match self.holding.borrow().holding.clone() {
            Some(holding_answer::Holding::Busy(busy)) => Ok(busy),
            _ => Err(Status::failed_precondition("this monitor has no machine")),
        }
    }

    fn now(&self, phase: u32) -> Result<Response<Busy>, Status> {
        let busy = Busy { phase, boots: 1, ..self.busy()? };
        self.holding.send_replace(HoldingAnswer {
            holding: Some(holding_answer::Holding::Busy(busy.clone())),
        });
        Ok(Response::new(busy))
    }

    /// Whether the machine `id` is the one the dock is for, waiting until the cluster has said which one that is.
    async fn is_ours(&self, id: &str) -> bool {
        let mut ours = self.shared.ours.subscribe();
        let known = tokio::time::timeout(HANDING, ours.wait_for(|ours| *ours != Ours::Asked)).await;
        matches!(known, Ok(Ok(ours)) if *ours == Ours::Named(id.to_owned()))
    }
}

#[tonic::async_trait]
impl Vmm for Stand {
    async fn holding(&self, _: Request<Unread>) -> Result<Response<HoldingAnswer>, Status> {
        Ok(Response::new(self.holding.borrow().clone()))
    }

    async fn hold(&self, _: Request<Unread>) -> Result<Response<Unread>, Status> {
        Ok(Response::new(Unread {}))
    }

    async fn take(&self, request: Request<TakeRequest>) -> Result<Response<Busy>, Status> {
        let order = request.into_inner();
        let machine = Machine::decode(&order.machine[..])
            .map_err(|error| Status::invalid_argument(error.to_string()))?;
        self.used.store(true, Ordering::Release);
        let fittings = order.fittings.unwrap_or_default();
        let state = fittings.state.map(|state| state.bytes);
        lock(&self.state).clone_from(&state);
        self.holding.send_replace(HoldingAnswer {
            holding: Some(holding_answer::Holding::Busy(Busy {
                holding: order.machine,
                phase: STOPPED,
                boots: 0,
            })),
        });
        let _ = self.shared.held.send(Held {
            memory: fittings.memory.unwrap_or_default(),
            disks: machine.blocks.into_iter().map(|block| (block.name, block.volume)).collect(),
            state,
        });
        Ok(Response::new(self.busy()?))
    }

    async fn start(&self, request: Request<StartRequest>) -> Result<Response<Busy>, Status> {
        self.now(if request.into_inner().paused == Some(true) { PAUSED } else { RUNNING })
    }

    async fn stop(&self, _: Request<Unread>) -> Result<Response<Busy>, Status> {
        self.now(STOPPED)
    }

    async fn pause(&self, _: Request<Unread>) -> Result<Response<Busy>, Status> {
        self.now(PAUSED)
    }

    async fn resume(&self, _: Request<Unread>) -> Result<Response<Busy>, Status> {
        self.now(RUNNING)
    }

    async fn throttle(&self, _: Request<Unread>) -> Result<Response<Busy>, Status> {
        Ok(Response::new(self.busy()?))
    }

    async fn gain(&self, _: Request<Unread>) -> Result<Response<Busy>, Status> {
        Ok(Response::new(self.busy()?))
    }

    async fn save(&self, _: Request<Unread>) -> Result<Response<Saved>, Status> {
        let filled = lock(&self.shared.filled).as_ref().map(|filled| filled.state.clone());
        filled
            .or_else(|| lock(&self.state).clone())
            .map(|bytes| Response::new(Saved { bytes }))
            .ok_or_else(|| Status::unavailable("ferry has not filled this machine yet"))
    }

    async fn seen(&self, _: Request<Unread>) -> Result<Response<Seen>, Status> {
        let filled = lock(&self.shared.filled).clone();
        filled
            .and_then(|filled| filled.assets)
            .map(|(assets, file)| Response::new(Seen { assets, file: file.display().to_string() }))
            .ok_or_else(|| Status::unavailable("ferry has not filled this machine yet"))
    }

    type ChangesStream = Answers<HoldingAnswer>;

    async fn changes(&self, _: Request<Unread>) -> Result<Response<Self::ChangesStream>, Status> {
        let changes = tokio_stream::wrappers::WatchStream::new(self.holding.subscribe()).map(Ok);
        Ok(Response::new(Box::pin(changes)))
    }

    type ConsoleStream = Answers<Characters>;

    async fn console(
        &self,
        _: Request<Streaming<Unread>>,
    ) -> Result<Response<Self::ConsoleStream>, Status> {
        Ok(Response::new(silent()))
    }

    type CallStream = Answers<Characters>;

    /// A call to the init inside the machine. Nothing runs in it, so ferry answers for it: yes, what you wanted begun
    /// has begun, and nobody in here needs to be told of anything.
    async fn call(
        &self,
        request: Request<Streaming<CallRequest>>,
    ) -> Result<Response<Self::CallStream>, Status> {
        let first = request.into_inner().message().await?;
        let method = first.map(|first| first.method).unwrap_or_default();
        let bytes = match method.as_str() {
            "/virtax.init.Init/Begin" => Begun { began: "ferry".to_owned() }.encode_to_vec(),
            "/virtax.init.Init/Told" => Vec::new(),
            _ => return Err(Status::unavailable("ferry holds this machine still: nothing runs in it")),
        };
        Ok(Response::new(Box::pin(tokio_stream::once(Ok(Characters { bytes })))))
    }

    type TelemetryStream = Answers<Unread>;

    async fn telemetry(&self, _: Request<Unread>) -> Result<Response<Self::TelemetryStream>, Status> {
        Ok(Response::new(silent()))
    }
}
