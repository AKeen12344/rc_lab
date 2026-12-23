//! Netlists made by QSPICE itself: `QUX.exe -Netlist drawing.qsch` turns the rolled drawing into
//! the circuit, and the calculator's own netlist only says which analysis and plots to run.
//!
//! Where a drawing cannot stand for the circuit (none yet, or parts it does not show), the
//! calculator's netlist is run instead, and the page says so.

use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(20);

/// Everything needed to get a netlist for one press of a simulate button.
#[derive(Debug, Clone)]
pub struct SimJob {
    /// The calculator's own netlist: its analysis and plot lines are always used, and all of it
    /// when the drawing cannot be.
    pub builtin: String,
    /// The drawing with the page's values filled in, or why there is none to use.
    pub drawing: Result<Vec<u8>, String>,
}

/// A netlist ready to run, and a line for the page saying who made it.
#[derive(Debug, Clone, PartialEq)]
pub struct Netlisted {
    pub netlist: String,
    pub note: String,
}

impl SimJob {
    /// Runs QSPICE's netlister if there is a drawing for it. `netlister` is `QUX.exe`.
    pub fn resolve(self, netlister: &Path) -> Netlisted {
        let note = match self.drawing {
            Ok(bytes) => {
                match netlist_drawing(netlister, &bytes).and_then(|c| combine(&c, &self.builtin)) {
                    Ok(netlist) => {
                        return Netlisted {
                            netlist,
                            note: "Netlist: made by QSPICE from the drawing.".into(),
                        }
                    }
                    Err(e) => {
                        format!("Netlist: built by RC Lab; QSPICE could not use the drawing: {e}")
                    }
                }
            }
            Err(why) => format!("Netlist: built by RC Lab, because {why}."),
        };
        Netlisted {
            netlist: self.builtin,
            note,
        }
    }
}

/// Writes the drawing to a scratch folder, netlists it and reads the result back.
fn netlist_drawing(netlister: &Path, drawing: &[u8]) -> Result<String, String> {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "rc_lab_netlist_{}_{}",
        std::process::id(),
        RUNS.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let result = run_netlister(netlister, drawing, &dir);
    // Scratch files only; a folder that will not go is not worth reporting.
    let _ = fs::remove_dir_all(&dir);
    result
}

fn run_netlister(netlister: &Path, drawing: &[u8], dir: &Path) -> Result<String, String> {
    let schematic = dir.join("drawing.qsch");
    let printed = dir.join("stdout.txt");
    fs::write(&schematic, drawing).map_err(|e| format!("{}: {e}", schematic.display()))?;
    let out = File::create(&printed).map_err(|e| format!("{}: {e}", printed.display()))?;
    let mut child = Command::new(netlister)
        .arg("-Netlist")
        .arg(&schematic)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", netlister.display()))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < TIMEOUT => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the netlister did not finish".into());
            }
        }
    }
    // QSPICE's documentation of the switch does not say where the netlist goes, so take a file
    // beside the drawing if there is one, else what was printed.
    [
        schematic.with_extension("cir"),
        schematic.with_extension("net"),
        printed,
    ]
    .iter()
    .filter_map(|p| fs::read(p).ok())
    .map(|bytes| rc_filter_lab::qsch::parse::decode_text(&bytes))
    .find(|text| !text.trim().is_empty())
    .ok_or_else(|| "the netlister produced nothing".into())
}

fn is_control(line: &str) -> bool {
    let word = line.split_whitespace().next().unwrap_or("");
    [".ac", ".tran", ".trans", ".dc", ".op", ".plot", ".end"]
        .iter()
        .any(|c| word.eq_ignore_ascii_case(c))
}

/// The node names a `.plot` line reads, from its `v(name)` terms.
fn plotted_nodes(line: &str) -> Vec<String> {
    line.to_ascii_lowercase()
        .split("v(")
        .skip(1)
        .filter_map(|rest| rest.split_once(')').map(|(node, _)| node.to_string()))
        .collect()
}

/// The circuit QSPICE netlisted from the drawing, run with the calculator's analysis and plots.
/// A plot of a node the drawing does not have is left out, and the drawing's own plots are kept
/// if that leaves none.
pub fn combine(from_drawing: &str, builtin: &str) -> Result<String, String> {
    let circuit: Vec<&str> = from_drawing
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty() && !is_control(l))
        .collect();
    let is_part = |l: &&str| !l.starts_with(['*', '.', '+']);
    if !circuit.iter().any(is_part) {
        return Err("its netlist has no parts".into());
    }
    let nodes: Vec<String> = circuit
        .iter()
        .filter(|l| is_part(l))
        .flat_map(|l| l.split_whitespace().skip(1))
        .map(str::to_ascii_lowercase)
        .collect();

    let mut out: Vec<&str> = Vec::new();
    if !circuit[0].starts_with('*') {
        // The first line of a netlist is its title.
        out.push("* RC Lab");
    }
    out.extend(&circuit);
    let mut plots: Vec<&str> = builtin
        .lines()
        .filter(|l| l.starts_with(".plot"))
        .filter(|l| plotted_nodes(l).iter().all(|n| nodes.contains(n)))
        .collect();
    if plots.is_empty() {
        plots = from_drawing
            .lines()
            .filter(|l| l.starts_with(".plot"))
            .collect();
    }
    if plots.is_empty() && builtin.lines().any(|l| l.starts_with(".plot")) {
        return Err("it has no Vout net to plot".into());
    }
    out.extend(plots);
    out.extend(
        builtin
            .lines()
            .filter(|l| l.starts_with(".ac") || l.starts_with(".tran")),
    );
    out.push(".end");
    Ok(out.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILTIN: &str = "* RC filter\nV1 N01 0 AC =1\nR1 N01 Vout 1e3\n.plot v(Vout)\n\
                           .ac dec 20 1e1 1e5\n.end\n";

    #[test]
    fn the_circuit_is_the_drawings_and_the_analysis_is_the_pages() {
        let drawn = "V1 N01 0 AC =1\r\nR1 N01 Vout 4.7k\r\nC1 Vout 0 100n\r\n\
                     .tran 5m\r\n.plot V(N01)\r\n.end\r\n";
        assert_eq!(
            combine(drawn, BUILTIN).unwrap(),
            "* RC Lab\nV1 N01 0 AC =1\nR1 N01 Vout 4.7k\nC1 Vout 0 100n\n.plot v(Vout)\n\
             .ac dec 20 1e1 1e5\n.end\n"
        );
    }

    #[test]
    fn a_drawing_without_the_plotted_node_keeps_its_own_plot() {
        let drawn = "R1 N03 0 120\n.plot V(N03)\n";
        let out = combine(drawn, BUILTIN).unwrap();
        assert!(
            out.contains(".plot V(N03)") && !out.contains("v(Vout)"),
            "{out}"
        );
        assert!(combine(".tran 1m\n", BUILTIN).is_err());
        // Nothing to plot at all: the calculator's netlist runs instead.
        assert!(combine("R1 N03 0 120\n", BUILTIN).is_err());
    }

    #[test]
    fn without_a_drawing_the_calculators_netlist_runs_and_says_why() {
        let job = SimJob {
            builtin: BUILTIN.into(),
            drawing: Err("there is no drawing".into()),
        };
        let done = job.resolve(Path::new("unused"));
        assert_eq!(done.netlist, BUILTIN);
        assert!(done.note.ends_with("because there is no drawing."));
    }

    #[cfg(unix)]
    #[test]
    fn the_netlister_is_run_on_the_drawing_and_its_file_is_read() {
        use std::os::unix::fs::PermissionsExt;
        // Stands in for `QUX.exe -Netlist file.qsch`, writing file.cir.
        let fake = std::env::temp_dir().join(format!("rc_lab_fake_qux_{}", std::process::id()));
        fs::write(
            &fake,
            "#!/bin/sh\n[ \"$1\" = -Netlist ] && cp \"$2\" \"${2%.qsch}.cir\"\n",
        )
        .unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        let job = SimJob {
            builtin: BUILTIN.into(),
            drawing: Ok(b"R9 N01 Vout 2k\n".to_vec()),
        };
        let done = job.resolve(&fake);
        let _ = fs::remove_file(&fake);
        assert!(done.netlist.contains("R9 N01 Vout 2k"), "{done:?}");
        assert!(done.note.contains("made by QSPICE"), "{done:?}");
    }
}
