//! Checkpoint client for the separately built official RTL.
/// Strength of proofs that identify recurring states by bridge checkpoint ID.
pub const PROJECTED_PROOF: &str = "Unbounded on the projected official digital checkpoint model under the stated contract. The bridge guards removal of x31. Independent formal equivalence of every omitted RTL state bit remains unproved.";
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub id: usize,
    pub oe: u32,
    pub data: u32,
    /// Optional wire field. -1 means the transition had no enabled GPIO read.
    pub gpio_read_pc: Option<i64>,
    pub quantum_enable: Option<u8>,
}
pub struct Bridge {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    pub cold_boot_half_cycles: Option<usize>,
    steps: HashMap<(usize, u32), Sample>,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Bridge {
    pub fn transitions(&self) -> usize {
        self.steps.len()
    }
    pub fn open(
        exe: &Path,
        fw: &Path,
        exact_prefix: usize,
        bypass: Option<u32>,
        quantum: Option<u32>,
    ) -> Result<Self> {
        let mut command = Command::new(exe);
        command.arg(fw).arg(exact_prefix.to_string());
        if let Some(mask) = bypass {
            command.arg(mask.to_string());
        }
        if let Some(q) = quantum {
            if bypass.is_none() {
                return Err("timed profile requires explicit synchronizer setting".into());
            }
            command.arg(q.to_string());
        }
        Self::spawn(command)
    }
    pub(crate) fn cycle(exe: &Path, fw: &Path, mask: u32) -> Result<Self> {
        let mut command = Command::new(exe);
        command
            .arg(fw)
            .arg("0")
            .arg(mask.to_string())
            .arg("cycle-batch");
        Self::spawn(command)
    }
    pub(crate) fn sampled(exe: &Path, fw: &Path, divider: u32) -> Result<Self> {
        let mut command = Command::new(exe);
        command
            .arg(fw)
            .args(["0", "0"])
            .arg(divider.to_string())
            .arg("sample-batch");
        Self::spawn(command)
    }
    fn spawn(mut command: Command) -> Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
            cold_boot_half_cycles: None,
            steps: HashMap::new(),
        })
    }
    pub fn read(&mut self) -> Result<Sample> {
        let mut s = String::new();
        loop {
            s.clear();
            if self.output.read_line(&mut s)? == 0 {
                return Err("official RTL bridge stopped before yielding a state".into());
            }
            if let Some(length) = s.strip_prefix("BOOT ") {
                self.cold_boot_half_cycles = Some(length.trim().parse()?);
            }
            if let Some(row) = s.strip_prefix("STATE ") {
                let fields = row.split_whitespace().collect::<Vec<_>>();
                if !(3..=5).contains(&fields.len()) {
                    return Err("invalid state bridge response".into());
                }
                return Ok(Sample {
                    id: fields[0].parse()?,
                    oe: fields[1].parse()?,
                    data: fields[2].parse()?,
                    gpio_read_pc: fields.get(3).map(|s| s.parse()).transpose()?,
                    quantum_enable: fields.get(4).map(|s| s.parse()).transpose()?,
                });
            }
        }
    }
    pub(crate) fn cycle_batch(
        &mut self,
        first: usize,
        count: usize,
        pin: u8,
        transitions: usize,
    ) -> Result<Vec<Sample>> {
        writeln!(self.input, "{first} {count} {pin}")?;
        self.input.flush()?;
        (0..transitions).map(|_| self.read()).collect()
    }
    pub fn step(&mut self, id: usize, input: u32) -> Result<Sample> {
        if let Some(s) = self.steps.get(&(id, input)) {
            return Ok(*s);
        }
        writeln!(self.input, "{id} {input}")?;
        self.input.flush()?;
        let s = self.read()?;
        self.steps.insert((id, input), s);
        Ok(s)
    }
}
