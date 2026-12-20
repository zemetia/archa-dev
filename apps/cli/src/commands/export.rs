use archa_api::{Api, ExportFormat, QualityPreset};

use super::Result;
use crate::cli::{ExportArgs, Format, Quality};

pub fn run(args: &ExportArgs) -> Result {
    let doc = Api::parse_document(&std::fs::read_to_string(&args.file)?)?;
    let format = match args.format {
        Format::Pdf => ExportFormat::Pdf,
        Format::Svg => ExportFormat::Svg,
        Format::Png => ExportFormat::Png,
    };
    let quality = match args.quality {
        Quality::Draft => QualityPreset::Draft,
        Quality::Standard => QualityPreset::Standard,
        Quality::Print => QualityPreset::Print,
    };
    let done = Api::export_to_path(&doc, format, quality, &args.out)?;
    println!("wrote {} ({} bytes)", done.path, done.bytes);
    Ok(())
}
