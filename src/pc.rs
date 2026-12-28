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
    result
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
