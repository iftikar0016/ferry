//! One server of a test without virtax, told what to do by words on its input, a line for each: a front, or a server that a
//! machine behind one is on, or both ends of a move between two such servers.

use ferry_way::{Behind, Door, Ends, Front, Line, Seat, Served, Side, TCP, UDP, public};

fn key(text: &str) -> [u8; 32] {
    std::array::from_fn(|at| u8::from_str_radix(&text[2 * at..2 * at + 2], 16).expect("a key in hex"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn main() -> anyhow::Result<()> {
    let front = Front(0xa1);
    let mut behind = Behind { number: 7, machine: "10.64.0.3".parse()?, at: Seat(5), may: Vec::new(), doors: Vec::new() };
    let mut served = Served { id: 1, number: 7, seat: Seat(5) };
    let mut line = Line::new(0x0102_0304, Side::Old);
    if let Some(of) = std::env::args().nth(1) {
        println!("{}", hex(&public(key(&of))));
        return Ok(());
    }
    for said in std::io::stdin().lines() {
        let said = said?;
        let words: Vec<&str> = said.split_whitespace().collect();
        let mut answer = String::new();
        match words[0] {
            // The front.
            "front" => front.lay(key(words[1]), words[2].parse()?, words[3], words[4].parse()?)?,
            "lets" => {
                front.lets(Seat(words[1].parse()?), key(words[2]), None)?;
                behind.may.push(Seat(words[1].parse()?));
            }
            "door" => behind.doors.push(Door { protocol: if words[1] == "udp" { UDP } else { TCP }, outer: words[2].parse()?, inner: words[3].parse()? }),
            "at" => {
                behind.at = Seat(words[1].parse()?);
                front.knows(&[behind.clone()])?;
            }
            "only" => {
                behind.may.retain(|seat| seat.0.to_string() == words[1]);
                front.knows(&[behind.clone()])?;
            }
            // A server.
            "serves" => {
                served = Served { id: words[4].parse()?, seat: Seat(words[4].parse()?), ..served };
                served.lay(key(words[1]), key(words[2]), words[3].parse()?)?;
            }
            "lead" => served.lead(words[1], behind.machine, words.get(2).map(|_| &line))?,
            "after" => served.after((words[1] == "yes").then_some(&line))?,
            "known" => answer = served.known()?.iter().map(|flow| hex(flow)).collect::<Vec<_>>().join(" "),
            "others" => answer = served.others()?.iter().map(|flow| hex(flow)).collect::<Vec<_>>().join(" "),
            "learn" => {
                let flow = |text: &&str| std::array::from_fn(|at| u8::from_str_radix(&text[2 * at..2 * at + 2], 16).expect("a flow in hex"));
                served.learns(&words[1..].iter().map(flow).collect::<Vec<_>>())?;
            }
            // The line of a move.
            "line" => {
                line = Line::new(0x0102_0304, if words[1] == "old" { Side::Old } else { Side::New });
                line.lay(&Ends { own: key(words[2]), other: key(words[3]), port: words[4].parse()?, at: words[5].parse().ok() })?;
                line.lay_relay()?;
            }
            "way" => line.lead(words[1], behind.machine)?,
            "forward" => line.forward(true)?,
            "gather" => line.gather(),
            "release" => line.let_go(),
            "gone" => line.is_gone(true)?,
            "open" => answer = line.open()?.to_string(),
            "expects" => {
                // FAR FAR-PORT NEAR-PORT, for a connection of TCP.
                let far: std::net::Ipv4Addr = words[1].parse()?;
                let port = |text: &str| -> anyhow::Result<[u8; 2]> { Ok(text.parse::<u16>()?.to_be_bytes()) };
                line.expects(&[[&far.octets()[..], &port(words[3])?, &port(words[2])?, &[TCP, 0, 0, 0]].concat().try_into().expect("12 bytes")])?;
            }
            "knocks" => line.knocks(&line.through()?)?,
            "through" => answer = line.through()?.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "),
            "end" => break,
            other => anyhow::bail!("{other} is nothing this knows"),
        }
        println!("{} {answer}", words[0]);
    }
    Ok(())
}
