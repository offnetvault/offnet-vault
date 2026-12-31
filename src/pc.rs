//! Ephemeral snapshot. The browser saves a budget only after profile review.
use serde_json::{Value, json};

#[cfg(all(windows, target_env = "msvc"))]
#[repr(C)]
#[derive(Clone, Copy)]
struct Adapter {
    dedicated: u64,
    name: [u16; 128],
}
#[cfg(all(windows, target_env = "msvc"))]
unsafe extern "C" {
    fn vault_pc(total: *mut u64, available: *mut u64, adapters: *mut Adapter, capacity: u32)
    -> i32;
}

pub fn snapshot() -> Value {
    let mut result = json!({
        "arch":std::env::consts::ARCH,
        "threads":std::thread::available_parallelism().ok().map(usize::from),
        "ram":null,"available":null,"adapters":[],"gpuScan":false
    });
    #[cfg(all(windows, target_env = "msvc"))]
    {
        let (mut total, mut free) = (0, 0);
        let mut slots = [Adapter {
            dedicated: 0,
            name: [0; 128],
        }; 12];
        // SAFETY: pc.cpp writes at most capacity repr(C) records into this
        // buffer, and does not keep any of these pointers after the call.
        let count = unsafe {
            vault_pc(
                &mut total,
                &mut free,
                slots.as_mut_ptr(),
                slots.len() as u32,
            )
        };
        if total > 0 {
            result["ram"] = json!(total);
            result["available"] = json!(free.min(total));
        }
        if let Ok(n) = usize::try_from(count)
            && n <= slots.len()
        {
            result["gpuScan"] = json!(true);
            result["adapters"] = Value::Array(
                slots[..n]
                    .iter()
                    .map(|gpu| {
                        let len = gpu
                            .name
                            .iter()
                            .position(|&x| x == 0)
                            .unwrap_or(gpu.name.len());
                        let name = String::from_utf16_lossy(&gpu.name[..len]);
                        json!({"name":name.trim(),"dedicated":gpu.dedicated})
                    })
                    .collect(),
            );
        }
    }
    #[cfg(not(windows))]
    {
        let memory = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        if let Some(total) = linux::memory(&memory, "MemTotal:") {
            result["ram"] = json!(total);
            result["available"] =
                json!(linux::memory(&memory, "MemAvailable:").map(|n| n.min(total)));
        }
        if let Some(cards) = linux::cards() {
            result["gpuScan"] = json!(true);
            result["adapters"] = json!(cards);
        }
    }
    result
}

#[cfg(not(windows))]
mod linux {
    use serde_json::{Value, json};
    use std::{
        fs,
        path::Path,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    pub(super) fn memory(text: &str, key: &str) -> Option<u64> {
        let line = text.lines().find_map(|l| l.strip_prefix(key))?;
        let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
        kib.checked_mul(1024)
    }
    pub(super) fn cards() -> Option<Vec<Value>> {
        let names = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"]
            .iter()
            .find_map(|p| fs::read(p).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        let mut nvidia = driver_report().unwrap_or_default().into_iter();
        let mut found: Vec<_> = fs::read_dir("/sys/class/drm")
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
                name.strip_prefix("card")
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            })
            .collect();
        found.sort();
        let cards = found.iter().filter_map(|card| {
            let read = |name: &str| fs::read_to_string(card.join("device").join(name)).ok();
            let id = |name: &str| Some(read(name)?.trim().strip_prefix("0x")?.to_owned());
            let (vendor, device) = (id("vendor")?, id("device")?);
            if vendor == "10de"
                && let Some(card) = nvidia.next()
            {
                return Some(card);
            }
            let dedicated = read("mem_info_vram_total").and_then(|n| n.trim().parse::<u64>().ok());
            Some(json!({"name":title(&names, &vendor, &device),"dedicated":dedicated}))
        });
        Some(cards.take(12).collect())
    }
    // The list of PCI devices that comes with the system. Newer cards than the
    // list still get the name of their maker.
    pub(super) fn title(list: &str, vendor: &str, device: &str) -> String {
        let mut lines = list
            .lines()
            .skip_while(|l| !l.strip_prefix(vendor).is_some_and(|r| r.starts_with("  ")));
        let maker = lines.next().map(|l| l[vendor.len()..].trim());
        let model = lines.take_while(|l| l.starts_with('\t')).find_map(|l| {
            let name = l.strip_prefix('\t')?.strip_prefix(device)?;
            name.starts_with("  ").then(|| name.trim())
        });
        let model = model.map(|m| {
            m.split_once('[')
                .and_then(|(_, m)| m.split(']').next())
                .unwrap_or(m)
        });
        let maker = match vendor {
            "10de" => "NVIDIA",
            "1002" => "AMD",
            "8086" => "Intel",
            _ => maker.unwrap_or("Unknown"),
        };
        format!("{maker} {}", model.unwrap_or("graphics"))
    }
    // Only NVIDIA's own program knows the memory size of its cards.
    fn driver_report() -> Option<Vec<Value>> {
        let tool = Path::new("/usr/bin/nvidia-smi");
        if !tool.is_file() {
            return None;
        }
        let mut child = Command::new(tool)
            .args([
                "--query-gpu=name,memory.total",
                "--format=csv,noheader,nounits",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let start = Instant::now();
        while child.try_wait().ok()?.is_none() {
            if start.elapsed() > Duration::from_secs(5) {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let output = child.wait_with_output().ok()?;
        output
            .status
            .success()
            .then(|| report(&String::from_utf8_lossy(&output.stdout)))
    }
    pub(super) fn report(text: &str) -> Vec<Value> {
        text.lines()
            .filter_map(|line| {
                let (name, mib) = line.rsplit_once(',')?;
                let bytes = mib.trim().parse::<u64>().ok()?.checked_mul(1 << 20)?;
                Some(json!({"name":name.trim(),"dedicated":bytes}))
            })
            .collect()
    }
}
#[test]
#[cfg(not(windows))]
fn linux_memory_and_card_names() {
    let text = "MemTotal:       32768000 kB\nMemFree:  1 kB\nMemAvailable:   1024 kB\n";
    assert_eq!(linux::memory(text, "MemTotal:"), Some(32768000 * 1024));
    assert_eq!(linux::memory(text, "MemAvailable:"), Some(1 << 20));
    assert_eq!(linux::memory("MemTotal: lots", "MemTotal:"), None);
    let list = "# list\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t73bf  Navi 21 [Radeon RX 6800/6900 XT]\n\t\t1002 0e3a  Board\n10de  NVIDIA Corporation\n\t2206  GA102 [GeForce RTX 3080]\n1af4  Red Hat, Inc.\n\t1050  Virtio 1.0 GPU\n";
    for (vendor, device, name) in [
        ("1002", "73bf", "AMD Radeon RX 6800/6900 XT"),
        ("10de", "2206", "NVIDIA GeForce RTX 3080"),
        ("10de", "73bf", "NVIDIA graphics"),
        ("1af4", "1050", "Red Hat, Inc. Virtio 1.0 GPU"),
        ("8086", "9a49", "Intel graphics"),
        ("abcd", "0001", "Unknown graphics"),
    ] {
        assert_eq!(linux::title(list, vendor, device), name);
    }
    let cards = linux::report("NVIDIA GeForce RTX 3080, 10240\nbroken\nNVIDIA T4, [N/A]\n");
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0]["dedicated"], 10240u64 << 20);
    let pc = snapshot();
    assert!(pc["available"].as_u64().unwrap() <= pc["ram"].as_u64().unwrap());
}
#[test]
#[cfg(all(windows, target_env = "msvc"))]
fn local_memory_bounds() {
    assert_eq!(std::mem::size_of::<Adapter>(), 264);
    let pc = snapshot();
    let total = pc["ram"].as_u64().unwrap();
    assert!(total > 0 && pc["available"].as_u64().unwrap() <= total);
    assert!(pc["adapters"].as_array().unwrap().len() <= 12);
    assert!(pc.get("username").is_none());
}
