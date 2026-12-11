//! Teste de escrita idêntica nos relatórios de feature da coleção 0xFF03.
//!
//! 1. lê 0xA0/0xA1
//! 2. escreve de volta exatamente os mesmos bytes
//! 3. lê de novo e compara
//!
//! Se a escrita for recusada, o canal está fechado e nada muda no headset.
use hidapi::HidApi;

fn open(api: &HidApi, usage_page: u16, usage: u16) -> Option<hidapi::HidDevice> {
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

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let api = HidApi::new()?;
    let Some(dev) = open(&api, 0xff03, 0x0020) else {
        println!("coleção 0xFF03 não encontrada");
        return Ok(());
    };
    println!("0xFF03 aberta\n");

    // ---- leituras iniciais ----
    let mut a0 = [0u8; 35];
    a0[0] = 0xa0;
    let n0 = dev.get_feature_report(&mut a0)?;
    println!("GET  0xA0 ({n0}B): {}", hex(&a0[..n0]));

    let mut a1 = [0u8; 35];
    a1[0] = 0xa1;
    let n1 = dev.get_feature_report(&mut a1)?;
    println!("GET  0xA1 ({n1}B): {}", hex(&a1[..n1]));

    let mut a1b = [0u8; 23];
    a1b[0] = 0xa1;
    let n1b = dev.get_feature_report(&mut a1b)?;
    println!("GET  0xA1 23B   ({n1b}B): {}", hex(&a1b[..n1b]));

    println!("\n--- escrita idêntica ---");

    // 0xA1 com 23 bytes (ID + 22 de payload, conforme o descritor)
    let mut w1 = [0u8; 23];
    w1.copy_from_slice(&a1b[..23]);
    match dev.send_feature_report(&w1) {
        Ok(()) => println!("SET  0xA1 (23B) aceito"),
        Err(e) => println!("SET  0xA1 (23B) RECUSADO: {e}"),
    }

    // 0xA1 com 35 bytes
    let mut w1b = [0u8; 35];
    w1b.copy_from_slice(&a1[..35]);
    match dev.send_feature_report(&w1b) {
        Ok(()) => println!("SET  0xA1 (35B) aceito"),
        Err(e) => println!("SET  0xA1 (35B) RECUSADO: {e}"),
    }

    // 0xA0 com 35 bytes (ID + 34)
    match dev.send_feature_report(&a0[..35]) {
        Ok(()) => println!("SET  0xA0 (35B) aceito"),
        Err(e) => println!("SET  0xA0 (35B) RECUSADO: {e}"),
    }

    println!("\n--- releitura ---");
    let mut r1 = [0u8; 35];
    r1[0] = 0xa1;
    let rn1 = dev.get_feature_report(&mut r1)?;
    println!("GET  0xA1 ({rn1}B): {}", hex(&r1[..rn1]));
    let mut r0 = [0u8; 35];
    r0[0] = 0xa0;
    let rn0 = dev.get_feature_report(&mut r0)?;
    println!("GET  0xA0 ({rn0}B): {}", hex(&r0[..rn0]));

    println!("\niguais? 0xA1={} 0xA0={}", r1 == a1, r0 == a0);

    // ---- último candidato: output report 0xB1 na coleção de status ----
    println!("\n--- output 0xB1 (0xFF01) ---");
    if let Some(out_dev) = open(&api, 0xff01, 0x0020) {
        for payload in [
            &[0xb1u8, 0x00][..],
            &[0xb1u8, 0x01][..],
            &[0xb1u8, 0x00, 0x00][..],
        ] {
            match out_dev.write(payload) {
                Ok(n) => println!("WRITE {:02x?} aceito ({n} bytes)", payload),
                Err(e) => println!("WRITE {:02x?} RECUSADO: {e}", payload),
            }
        }
    } else {
        println!("coleção 0xFF01 não encontrada");
    }

    Ok(())
}
