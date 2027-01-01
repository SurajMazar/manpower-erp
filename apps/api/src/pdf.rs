//! Printed documents, typeset with Typst. Data reaches a template as JSON, never as template text.
use anyhow::{Result, anyhow};
use chrono::NaiveDate;
use serde_json::Value;
use typst_as_lib::TypstEngine;

static FONTS: [&[u8]; 4] = [include_bytes!("../assets/fonts/NotoSans_400Regular.ttf"), include_bytes!("../assets/fonts/NotoSans_700Bold.ttf"), include_bytes!("../assets/fonts/NotoSansDevanagari_400Regular.ttf"), include_bytes!("../assets/fonts/NotoSansDevanagari_700Bold.ttf")];

fn template(name: &str) -> Result<&'static str> {
    Ok(match name { "receipt" => include_str!("../assets/templates/receipt.typ"), "labels" => include_str!("../assets/templates/labels.typ"), "packet" => include_str!("../assets/templates/packet.typ"), "report" => include_str!("../assets/templates/report.typ"), "voucher" => include_str!("../assets/templates/voucher.typ"), _ => return Err(anyhow!("unknown template {name}")) })
}
pub async fn render(name: &str, data: Value, files: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>> {
    let main = template(name)?;
    tokio::task::spawn_blocking(move || {
        let data = serde_json::to_vec(&data)?;
        let mut all: Vec<(&str, &[u8])> = vec![("data.json", &data)];
        all.extend(files.iter().map(|(n, b)| (n.as_str(), b.as_slice())));
        let engine = TypstEngine::builder().main_file(main).fonts(FONTS).with_static_file_resolver(all).build();
        let doc = engine.compile().output.map_err(|e| anyhow!("typesetting failed: {e}"))?;
        typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).map_err(|e| anyhow!("pdf export failed: {e:?}"))
    }).await?
}
pub fn qr(text: &str) -> Result<Vec<u8>> { Ok(qrcode::QrCode::new(text.as_bytes())?.render::<qrcode::render::svg::Color>().min_dimensions(160, 160).build().into_bytes()) }
pub fn barcode(text: &str) -> Result<Vec<u8>> {
    // Code 128, character set B.
    let bars = barcoders::sym::code128::Code128::new(format!("\u{0181}{text}")).map_err(|e| anyhow!("{e:?}"))?.encode();
    let rects: String = bars.iter().enumerate().filter(|(_, b)| **b == 1).map(|(i, _)| format!("<rect x=\"{i}\" y=\"0\" width=\"1.02\" height=\"40\"/>")).collect();
    Ok(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} 40\" preserveAspectRatio=\"none\">{rects}</svg>", bars.len()).into_bytes())
}
/// "2024-07-16 (2081-04-01 BS)" from an AD date or timestamp.
pub fn both_dates(s: Option<&str>) -> Option<String> {
    let s = s?;
    let d: NaiveDate = chrono::DateTime::parse_from_rfc3339(s).map(|t| t.with_timezone(&chrono_tz::Asia::Kathmandu).date_naive()).or_else(|_| s.get(..10).unwrap_or(s).parse()).ok()?;
    Some(match erp_domain::calendar::to_bs(d) { Some(b) => format!("{d} ({b} BS)"), None => d.to_string() })
}
