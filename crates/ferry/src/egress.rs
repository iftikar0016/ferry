//! What a machine may send to the outside goes with it: read from the cluster at a push, asked of the next at a landing.

use anyhow::{Result, bail};
use ferry_bill::{Egress as Carried, Machine, Net as CarriedNet, Rule as CarriedRule};
use virtax::{Action, Egress, Net, NetworkId, Ports, Protocol, Rule};

/// What virtax says of a net, as a link holds it.
///
/// # Errors
///
/// When it says something this ferry does not know: then nothing is guessed.
pub fn carried(egress: &Egress) -> Result<Carried> {
    let rule = |rule: &Rule| -> Result<CarriedRule> {
        Ok(CarriedRule {
            allow: match rule.action {
                Action::Allow => true,
                Action::Deny => false,
                other => bail!("virtax has a network rule that does {other}, which this ferry does not know"),
            },
            to: rule.to.clone(),
            protocol: match rule.protocol {
                None => None,
                Some(Protocol::Tcp) => Some("tcp".to_owned()),
                Some(Protocol::Udp) => Some("udp".to_owned()),
                Some(Protocol::Icmp) => Some("icmp".to_owned()),
                Some(other) => bail!("virtax has a network rule for {other}, which this ferry does not know"),
            },
            ports: rule
                .ports
                .iter()
                .map(|ports| match *ports {
                    Ports::One(port) => (port, port),
                    Ports::Span(from, to) => (from, to),
                })
                .collect(),
        })
    };
    Ok(match egress {
        Egress::Everything => Carried::Everything,
        Egress::Nothing => Carried::Nothing,
        Egress::Rules(rules) => Carried::Rules(rules.iter().map(rule).collect::<Result<_>>()?),
    })
}

fn asked(egress: &Carried) -> Result<Egress> {
    let rule = |rule: &CarriedRule| -> Result<Rule> {
        let mut asked = if rule.allow { Rule::allow(&rule.to) } else { Rule::deny(&rule.to) };
        match rule.protocol.as_deref() {
            None => {}
            Some("tcp") => asked = asked.protocol(Protocol::Tcp),
            Some("udp") => asked = asked.protocol(Protocol::Udp),
            Some("icmp") => asked = asked.protocol(Protocol::Icmp),
            Some(other) => bail!("the link has a network rule for {other}, which this ferry does not know"),
        }
        for &(from, to) in &rule.ports {
            asked = asked.ports(if from == to { Ports::One(from) } else { Ports::Span(from, to) });
        }
        Ok(asked)
    };
    Ok(match egress {
        Carried::Everything => Egress::Everything,
        Carried::Nothing => Egress::Nothing,
        Carried::Rules(rules) => Egress::Rules(rules.iter().map(rule).collect::<Result<_>>()?),
    })
}

/// The net to ask the cluster for, with what the machine may send as it was. Where the link does not say, it may send
/// everything: that was agreed to before ([`unsaid`]).
///
/// # Errors
///
/// When the link holds a rule this ferry does not know.
pub fn net(carried: &CarriedNet, network: &NetworkId) -> Result<Net> {
    let egress = carried.egress.as_ref().map_or(Ok(Egress::Everything), asked)?;
    Ok(Net::new(&carried.name, network).egress(egress))
}

/// The cards of which the link does not say what the machine may send through them.
pub fn unsaid(machine: &Machine) -> Vec<&str> {
    machine.nets.iter().filter(|net| net.egress.is_none()).map(|net| net.name.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_machine_may_send_comes_along_as_it_was() {
        let rules = Egress::Rules(vec![
            Rule::allow("10.0.0.0/8").protocol(Protocol::Tcp).ports(Ports::One(443)).ports(Ports::Span(8000, 8080)),
            Rule::deny("169.254.0.0/16"),
            Rule::deny("0.0.0.0/0").protocol(Protocol::Udp),
        ]);
        for egress in [Egress::Everything, Egress::Nothing, rules] {
            let on_the_bill = CarriedNet { name: "eth0".into(), names: vec![], egress: Some(carried(&egress).unwrap()) };
            let read = serde_json::from_slice(&serde_json::to_vec(&on_the_bill).unwrap()).unwrap();
            let network: NetworkId = "net_a".parse().unwrap();
            assert_eq!(net(&read, &network).unwrap().egress, egress);
        }
    }

    #[test]
    fn a_link_from_before_does_not_pass_for_one_without_rules() {
        let old: CarriedNet = serde_json::from_str(r#"{"name":"eth0","names":[]}"#).unwrap();
        let new = CarriedNet { egress: Some(Carried::Everything), ..old.clone() };
        assert_eq!(unsaid(&Machine { nets: vec![old], ..Machine::default() }), ["eth0"]);
        assert!(unsaid(&Machine { nets: vec![new], ..Machine::default() }).is_empty());
    }

    #[test]
    fn a_rule_ferry_does_not_know_is_refused() {
        let rule = CarriedRule { allow: false, to: "0.0.0.0/0".into(), protocol: Some("sctp".into()), ports: vec![] };
        assert!(asked(&Carried::Rules(vec![rule])).is_err());
    }
}
