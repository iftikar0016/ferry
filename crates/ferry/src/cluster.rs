//! What ferry asks of the cluster, through virtax's own API.

use std::net::UdpSocket;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use virtax::{
    Client, DiskId, Machine, MachineId, Member, NetworkId, NodeName, Point, PointId, PointState,
    RemoveDisks, Worker,
};

/// Connects to the API that `VIRTAX_API` names, with the key in `VIRTAX_API_KEY`.
pub async fn connect() -> Result<Client> {
    Client::from_env()
        .await
        .context("cannot reach the cluster's API: set VIRTAX_API to its address and VIRTAX_API_KEY to a key")
}

/// How many workers the cluster has.
pub async fn workers(client: &Client) -> Result<usize> {
    let nodes = client.nodes().await.context("the cluster does not say its workers")?;
    Ok(nodes.members.iter().filter(|member| matches!(member, Member::Worker(_))).count())
}

/// The worker this computer is.
pub async fn worker_here(client: &Client) -> Result<Worker> {
    let nodes = client.nodes().await.context("the cluster does not say its workers")?;
    let mut workers = nodes.members.into_iter().filter_map(|member| match member {
        Member::Worker(worker) => Some(*worker),
        _ => None,
    });
    // An address one can listen at is one's own.
    workers
        .find(|worker| UdpSocket::bind((worker.at.as_str(), 0)).is_ok())
        .context("this computer is none of the cluster's workers: ferry runs on the worker the machine is on")
}

/// The machine called `name`, or with that id.
pub async fn machine(client: &Client, name: &str) -> Result<Machine> {
    let mut found: Vec<Machine> = client
        .machines()
        .list()
        .await?
        .into_iter()
        .filter(|machine| machine.name == name || machine.id.as_str() == name)
        .collect();
    match (found.pop(), found.len()) {
        (Some(machine), 0) => Ok(machine),
        (None, _) => bail!("there is no machine called {name}"),
        (Some(_), more) => bail!("{} machines are called {name}: say the id of one", more + 1),
    }
}

/// The network a landed machine is put on: the one asked for, or the only one there is, or a new one.
pub async fn network(client: &Client, asked: Option<&str>) -> Result<NetworkId> {
    let networks = client.networks().list().await?;
    if let Some(asked) = asked {
        return networks
            .into_iter()
            .find(|network| network.name == asked || network.id.as_str() == asked)
            .map(|network| network.id)
            .with_context(|| format!("there is no network called {asked}"));
    }
    if let [only] = &networks[..] {
        return Ok(only.id.clone());
    }
    if let Some(ours) = networks.iter().find(|network| network.name == "ferry") {
        return Ok(ours.id.clone());
    }
    Ok(client.networks().create().name("ferry").await?.id)
}

/// What ferry made in the cluster on its way, to be taken away again however the way ends.
pub struct Traces {
    client: Client,
    machines: Vec<MachineId>,
    disks: Vec<DiskId>,
    points: Vec<PointId>,
}

impl Traces {
    pub fn new(client: &Client) -> Self {
        Self { client: client.clone(), machines: Vec::new(), disks: Vec::new(), points: Vec::new() }
    }

    /// A machine, which takes its disks with it.
    pub fn machine(&mut self, id: &MachineId) {
        self.machines.push(id.clone());
        self.disks.clear();
    }

    /// A disk no machine has yet.
    pub fn disk(&mut self, id: &DiskId) {
        self.disks.push(id.clone());
    }

    pub fn point(&mut self, id: &PointId) {
        self.points.push(id.clone());
    }

    /// Lets `id` stay.
    pub fn keep_point(&mut self, id: &PointId) {
        self.points.retain(|point| point != id);
    }

    /// Lets the machine `id` stay.
    pub fn keep_machine(&mut self, id: &MachineId) {
        self.machines.retain(|machine| machine != id);
    }

    /// Removes the machines, before the worker lets go of them.
    pub async fn remove_machines(&mut self) -> Result<()> {
        for id in std::mem::take(&mut self.machines) {
            let machine = self.client.machine(&id);
            within(MAKING, "the copy ferry made does not stop", machine.stop().force().wait()).await?;
            within(MAKING, "the copy ferry made is not removed", machine.remove().disks(RemoveDisks::All)).await?;
        }
        Ok(())
    }

    /// Removes everything that is left.
    pub async fn remove(mut self) -> Result<()> {
        let machines = self.remove_machines().await;
        for id in &self.points {
            self.client.point(id).remove().await?;
        }
        for id in &self.disks {
            self.client.disk(id).remove().await?;
        }
        machines
    }
}

/// Waits for what the cluster was asked for, and says `what` does not come when it does not within `most`.
pub async fn within<T, E: Into<anyhow::Error>>(
    most: Duration,
    what: &str,
    waiting: impl IntoFuture<Output = Result<T, E>>,
) -> Result<T> {
    match tokio::time::timeout(most, waiting.into_future()).await {
        Ok(came) => came.map_err(Into::into),
        Err(_) => bail!("{what} within {} s", most.as_secs()),
    }
}

/// How long the cluster may take to keep a point or to make a disk.
pub const KEEPING: Duration = Duration::from_secs(300);
pub const MAKING: Duration = Duration::from_secs(60);

/// Waits until the point `id` is kept in the cluster's pool, whole.
pub async fn kept(client: &Client, id: &PointId) -> Result<Point> {
    let point = within(KEEPING, "the cluster does not keep the point", client.point(id).ready()).await?;
    match &point.state {
        PointState::Ready => Ok(point),
        PointState::Failed { why } => bail!("the cluster could not keep the point: {why}"),
        PointState::Keeping => bail!("the cluster still keeps the point"),
    }
}

/// Waits until `id` runs, and says why when it does not within `most`.
pub async fn running(client: &Client, id: &MachineId, most: Duration) -> Result<Machine> {
    let machine = client.machine(id);
    match tokio::time::timeout(most, machine.until(virtax::Phase::Running)).await {
        Ok(machine) => Ok(machine?),
        Err(_) => {
            let waiting = machine.get().await?.waiting;
            bail!(
                "the machine does not run after {} s: {}",
                most.as_secs(),
                waiting.as_deref().unwrap_or("the cluster does not say why")
            )
        }
    }
}

/// Whether the machine is on the worker `here`.
pub fn is_here(machine: &Machine, here: &NodeName) -> Result<()> {
    match &machine.on {
        Some(on) if on == here => Ok(()),
        Some(on) => bail!("{} runs on the worker {on}: run ferry there", machine.name),
        None => bail!("{} does not run: start or wake it first", machine.name),
    }
}
