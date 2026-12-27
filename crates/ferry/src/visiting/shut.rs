//! While virtax lets go of a machine and starts it into ferry's hands, nothing at this server has its address for a moment.
//! Whatever comes for it then would reach the server's own network, which says that nobody is there, and every connection
//! would break. So that network hears nothing of it meanwhile. Whoever sent something sends it again a little later.

use std::io::Write as _;
use std::net::Ipv4Addr;
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, ensure};
use virtax::{Client, PortProtocol};

/// The server's own network hears nothing for the machine as long as this lives.
pub struct Shut(String);

fn nft(rules: &str) -> Result<()> {
    let mut nft = Command::new("nft").args(["-f", "-"]).stdin(Stdio::piped()).stderr(Stdio::piped()).spawn().context("the program nft does not start")?;
    nft.stdin.take().context("nft takes nothing")?.write_all(rules.as_bytes())?;
    let done = nft.wait_with_output()?;
    ensure!(done.status.success(), "nft: {}", String::from_utf8_lossy(&done.stderr).trim());
    Ok(())
}

impl Shut {
    /// For the machine with this address, and all public ports that lead to it.
    pub async fn before(client: &Client, number: u32, machine: &str, address: Ipv4Addr) -> Result<Self> {
        let table = format!("ferry_visit_{number:08x}");
        let ports = client.ports().list().await.context("the cluster does not say its public ports")?;
        let mut rules = format!("    ip daddr {address} drop\n");
        for port in ports.iter().filter(|port| port.to.as_ref().is_some_and(|to| to.machine.as_str() == machine)) {
            let protocol = if port.protocol == PortProtocol::Udp { "udp" } else { "tcp" };
            let family = if port.address.contains(':') { "ip6" } else { "ip" };
            rules.push_str(&format!("    {family} daddr {} {protocol} dport {} drop\n", port.address, port.port));
        }
        nft(&format!("table inet {table}\ndelete table inet {table}\ntable inet {table} {{\n  chain comes {{\n    type filter hook prerouting priority raw; policy accept;\n{rules}  }}\n}}\n"))?;
        Ok(Self(table))
    }

    /// Takes away what a ferry that was killed left.
    pub fn open(number: u32) {
        let table = format!("ferry_visit_{number:08x}");
        let _ = nft(&format!("table inet {table}\ndelete table inet {table}\n"));
    }
}

impl Drop for Shut {
    fn drop(&mut self) {
        let _ = nft(&format!("delete table inet {}\n", self.0));
    }
}
