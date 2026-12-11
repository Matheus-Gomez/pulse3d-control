//! Sonda crua dupla: escuta a coleção de status (0xFF01/0x20) e a vendor 0xFF00.
use std::time::{Duration, Instant};

fn open(
    api: &hidapi::HidApi,
    usage_page: u16,
    usage: u16,
) -> Option<hidapi::HidDevice> {
    let path = api
        .device_list()
        .find(|d| {
            d.vendor_id() == 0x054c
                && d.product_id() == 0x0d5e
                && d.usage_page() == usage_page
                && d.usage() == usage
        })
        .map(|d| d.path().to_owned())?;
    api.open_path(&path).ok()
}

fn pump(mut dev: hidapi::HidDevice, label: &'static str, t0: Instant) {
    let mut buf = [0u8; 128];
    let mut last: Option<Vec<u8>> = None;
    loop {
        match dev.read_timeout(&mut buf, 10_000) {
            Ok(n) if n > 0 => {
                let data = buf[..n].to_vec();
                if last.as_deref() == Some(&data[..]) {
                    continue;
                }
                let hex: Vec<String> = data.iter().map(|b| format!("{b:02x}")).collect();
                println!(
                    "{:>8.0}ms {label} len={} {}",
                    t0.elapsed().as_millis(),
                    n,
                    hex.join(" ")
                );
                last = Some(data);
            }
            Ok(_) => {}
            Err(e) => {
                println!("{label} erro: {e}");
                std::thread::sleep(Duration::from_millis(400));
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let api = hidapi::HidApi::new()?;
    let status = open(&api, 0xff01, 0x0020);
    let vendor = open(&api, 0xff00, 0x0001);
    println!(
        "status(0xff01/0x20): {}  vendor(0xff00/0x01): {}",
        status.is_some(),
        vendor.is_some()
    );
    println!("escutando 300 s");
    let t0 = Instant::now();
    let mut handles = Vec::new();
    if let Some(d) = status {
        handles.push(std::thread::spawn(move || pump(d, "STATUS", t0)));
    }
    let t0b = Instant::now();
    if let Some(d) = vendor {
        handles.push(std::thread::spawn(move || pump(d, "VENDOR", t0b)));
    }
    std::thread::sleep(Duration::from_secs(300));
    println!("fim");
    Ok(())
}
