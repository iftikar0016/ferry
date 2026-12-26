//! Lays one end of a line and leads a machine's packets, for a test without virtax:
//! `ends old|new KEY OTHERS-PUBLIC-KEY PORT AT|- MACHINES-PORT ADDRESS`, then words on its input: forward, hold, gather, release, gone, back, open, end.

use ferry_way::{Ends, Line, Side, public};

fn key(text: &str) -> [u8; 32] {
    std::array::from_fn(|at| u8::from_str_radix(&text[2 * at..2 * at + 2], 16).expect("a key in hex"))
}

fn main() -> anyhow::Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words[0] == "public" {
        println!("{}", public(key(&words[1])).iter().map(|byte| format!("{byte:02x}")).collect::<String>());
        return Ok(());
    }
    let line = Line::new(0x0102_0304, if words[0] == "old" { Side::Old } else { Side::New });
    line.lay(&Ends { own: key(&words[1]), other: key(&words[2]), port: words[3].parse()?, at: words[4].parse().ok() })?;
    line.lead(&words[5], words[6].parse()?)?;
    println!("ready {} {}", line.here(), line.there());
    for word in std::io::stdin().lines() {
        match word?.as_str() {
            "forward" => line.forward(true)?,
            "hold" => line.forward(false)?,
            "gather" => line.gather(),
            "release" => line.let_go(),
            "gone" => line.is_gone(true)?,
            "back" => line.is_gone(false)?,
            "open" => {}
            _ => break,
        }
        println!("{} open", line.open()?);
    }
    line.take_away();
    Ok(())
}
