//! Startup evidence from the pinned llama.cpp build. Only bounded, typed
//! fields survive startup. No console logs are saved or sent to the UI.
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, Read},
    sync::{Arc, LazyLock, Mutex},
};

#[derive(Default)]
struct Report {
    devices: BTreeMap<String, String>,
    buffers: BTreeMap<String, f64>,
    layers: Option<(u32, u32)>,
    no_gpu: bool,
    evidence: bool,
}

impl Report {
    fn line(&mut self, line: &str) {
        static GPU: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"using device (Vulkan[0-9]{1,2}) \(([a-zA-Z0-9 ._()+/-]{1,100}?)\)(?: \(| - |$)",
            )
            .unwrap()
        });
        static BUFFER: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\b(Vulkan[0-9]{1,2}) +model buffer size *= *([0-9]{1,7}\.[0-9]{1,3}) MiB")
                .unwrap()
        });
        static LAYERS: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"offloaded ([0-9]{1,4})/([0-9]{1,4}) layers to GPU").unwrap()
        });
        self.evidence |= line.contains("load_tensors") || line.contains("ggml_vulkan");
        self.no_gpu |= line.contains("no usable GPU")
            || line.contains("no Vulkan devices")
            || line.contains("No Vulkan devices");
        if let Some(m) = GPU.captures(line) {
            self.devices.insert(m[1].into(), m[2].into());
        } else if let Some(m) = BUFFER.captures(line)
            && let Ok(size) = m[2].parse::<f64>()
            && size > 0.0
        {
            *self.buffers.entry(m[1].into()).or_default() += size;
        } else if let Some(m) = LAYERS.captures(line)
            && let (Ok(n), Ok(total)) = (m[1].parse(), m[2].parse())
            && n <= total
            && total > 0
        {
            self.layers = Some((n, total));
        }
    }
    fn result(self) -> Value {
        let buffers = self
            .buffers
            .into_iter()
            .map(|(id, mib)| {
                json!({
                    "name":self.devices.get(&id).unwrap_or(&id),"id":id,"mib":mib
                })
            })
            .collect::<Vec<_>>();
        json!({"reported":self.evidence,"noGpu":self.no_gpu,"devices":buffers,"offloaded":self.layers.map(|l|l.0),"total":self.layers.map(|l|l.1)})
    }
}

#[derive(Default, Clone)]
pub struct Startup(Arc<Mutex<Option<Report>>>);
impl Startup {
    pub fn watch(pipe: std::process::ChildStdout) -> io::Result<Self> {
        let result = Self(Arc::new(Mutex::new(Some(Report::default()))));
        let worker = result.clone();
        std::thread::Builder::new()
            .name("vault-runtime-status".into())
            .spawn(move || worker.read(pipe))?;
        Ok(result)
    }
    pub fn finish(&self) -> Value {
        self.0
            .lock()
            .unwrap()
            .take()
            .map(Report::result)
            .unwrap_or(Value::Null)
    }
    fn read(&self, mut pipe: impl Read) {
        let mut buf = [0; 4096];
        let mut line = Vec::with_capacity(2048);
        while let Ok(n) = pipe.read(&mut buf) {
            if n == 0 {
                return;
            }
            let mut state = self.0.lock().unwrap();
            let Some(report) = state.as_mut() else {
                break;
            };
            for &byte in &buf[..n] {
                if matches!(byte, b'\n' | b'\r') {
                    if line.len() < 2048
                        && let Ok(s) = std::str::from_utf8(&line)
                    {
                        report.line(s);
                    }
                    line.clear();
                } else if line.len() < 2048 {
                    line.push(byte);
                }
            }
        }
        // Always drain after readiness so the server cannot stall on a full pipe.
        let _ = io::copy(&mut pipe, &mut io::sink());
    }
}

#[test]
fn distinguish_available_devices_from_placement() {
    let startup = Startup(Arc::new(Mutex::new(Some(Report::default()))));
    let data = format!(
        "{}offloaded 2/2 layers to GPU\nusing device Vulkan1 (Unused) (id) - 3072 MiB free\nllama_model_load_from_file_impl: using device Vulkan0 (AMD Radeon RX 7900 XTX) (0000:00) - 2048 MiB free\r\nload_tensors: Vulkan0 model buffer size = 123.45 MiB\nload_tensors: offloaded 18/25 layers to GPU\nprivate text\n",
        "x".repeat(5000)
    );
    startup.read(data.as_bytes());
    assert_eq!(
        startup.finish(),
        json!({"reported":true,"noGpu":false,"offloaded":18,"total":25,"devices":[{"name":"AMD Radeon RX 7900 XTX","id":"Vulkan0","mib":123.45}]})
    );
    assert!(startup.finish().is_null());
    let mut unknown = Report::default();
    unknown.line("using device Vulkan1 (Unused)");
    unknown.line("offloaded 9/4 layers to GPU");
    assert_eq!(
        unknown.result(),
        json!({"reported":false,"noGpu":false,"devices":[],"offloaded":null,"total":null})
    );
}
