use std::path::{Path, PathBuf};

use rsfv::sfv;
use rsfv::verify;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        print_help();
        return;
    }

    match args[1].as_str() {
        "--bench" => run_bench(&args),
        "--create" => run_create(&args),
        "--help" | "-h" => print_help(),
        other => {
            eprintln!("unknown option: {other}");
            print_help();
        }
    }
}

fn run_bench(args: &[String]) {
    if args.len() < 3 {
        eprintln!("usage: rsfv-cli --bench <checksum-file>");
        return;
    }

    let checksum_path = PathBuf::from(&args[2]);
    let (algorithm, entries) = match sfv::parse_checksum_file(&checksum_path) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("error: {error}");
            return;
        }
    };

    let base_dir = checksum_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    let inputs: Vec<verify::VerifyInput> = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| verify::VerifyInput {
            index,
            path: sfv::resolve_path(&base_dir, &entry.filename),
            expected: entry.checksum.clone(),
        })
        .collect();

    let result = verify::verify_all(
        inputs,
        verify::VerifyOptions {
            algorithm,
            on_progress: None,
            cancel: None,
        },
    );

    for outcome in &result.rows {
        let status = match &outcome.status {
            verify::RowStatus::Ok => "OK",
            verify::RowStatus::Mismatch => "MISMATCH",
            verify::RowStatus::Missing => "MISSING",
            verify::RowStatus::Error(error) => error.as_str(),
            verify::RowStatus::Pending => "PENDING",
        };
        let name = &entries[outcome.index].filename;
        let actual = outcome.actual.as_deref().unwrap_or("-");
        println!("{:<50} {:<10} {}", name, status, actual);
    }

    println!("{}", result.summary.text());
    println!("Wall clock: {:.3}s", result.elapsed.as_secs_f64());
}

fn run_create(args: &[String]) {
    if args.len() < 4 {
        eprintln!("usage: rsfv-cli --create <output.sfv|output.md5> <file>...");
        return;
    }

    let output = PathBuf::from(&args[2]);
    let algorithm = sfv::detect_algorithm(&output);
    let files: Vec<PathBuf> = args[3..].iter().map(PathBuf::from).collect();

    match sfv::create_checksum_file(&files, &output, algorithm) {
        Ok(()) => println!(
            "Wrote {} {} checksums to {}",
            files.len(),
            algorithm.name(),
            output.display()
        ),
        Err(error) => eprintln!("error: {error}"),
    }
}

fn print_help() {
    println!("RSFV CLI - benchmark and create checksum files\n");
    println!("Usage:");
    println!("  rsfv-cli --bench <file>          Verify a .sfv/.md5 file and print timings");
    println!("  rsfv-cli --create <out> <files>  Create a checksum file");
    println!("  rsfv-cli --help                  Show this help");
    println!("\nFor the GUI, run rsfv.exe.");
}
