pub mod builtin;
pub mod catalog;
pub mod consumer;
pub mod engine;
pub mod error;
pub mod export;
pub mod extract;
pub mod format;
pub mod grid;
pub mod model;
mod names;
pub mod ops;
mod reader;
pub mod status;

pub use builtin::{builtin_dir, set_builtin_dir};
pub use catalog::{config_backup_dir, config_dir, load, load_from, read_config, supported_extensions, FormatInfo, FormatSet};
pub use consumer::{
    chip_spectra_at, device_spectrum_at, nearest_voltage_index, matches_site, ChipSummary,
    DeviceSummary, SpectraSummary, SpectrumPoint,
};
pub use engine::{Attempt, ParseError};
pub use error::CoreError;
pub use export::{performance_csv, spectra_csv};
pub use extract::{parse_dir, parse_dir_with, parse_file, parse_file_with, DirOutcome, Failure, FileOutcome, Matched};
pub use format::FormatConfig;
pub use model::{Chip, DeviceData};
pub use status::{Notice, Stage, Stop};
