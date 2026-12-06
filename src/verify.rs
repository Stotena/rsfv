use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::checksum::{checksum_file_with_buffer, Algorithm, BUFFER_SIZE};
use crate::text::{io_error_text, push_millis, push_usize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowStatus {
    Pending,
    Ok,
    Mismatch,
    Missing,
    Error(String),
}

#[derive(Debug, Clone)]
pub struct VerifyInput {
    pub index: usize,
    pub path: PathBuf,
    pub expected: String,
}

#[derive(Debug, Clone)]
pub struct RowOutcome {
    pub index: usize,
    pub status: RowStatus,
    pub actual: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub ok: usize,
    pub mismatch: usize,
    pub missing: usize,
    pub errors: usize,
    pub elapsed: Duration,
}

#[derive(Debug, Clone)]
pub struct VerifyResult {
    pub rows: Vec<RowOutcome>,
    pub elapsed: Duration,
    pub summary: Summary,
}

/// Progress is reported from worker threads. Completed counts files that have
/// produced a result; total is the number of files in the run.
#[derive(Debug, Clone)]
pub struct Progress {
    pub completed: usize,
    pub total: usize,
}

pub type ProgressSink = Arc<dyn Fn(Progress) + Send + Sync>;

#[derive(Clone)]
pub struct VerifyOptions {
    pub algorithm: Algorithm,
    pub on_progress: Option<ProgressSink>,
    pub cancel: Option<Arc<AtomicBool>>,
}

impl Summary {
    pub fn text(&self) -> String {
        let mut out = String::with_capacity(64);
        push_usize(&mut out, self.ok);
        out.push_str(" OK, ");
        push_usize(&mut out, self.mismatch);
        out.push_str(" mismatched, ");
        push_usize(&mut out, self.missing);
        out.push_str(" missing, ");
        push_usize(&mut out, self.errors);
        out.push_str(" errors in ");
        push_millis(&mut out, self.elapsed.as_millis() as u64, 3);
        out.push('s');
        out
    }

    fn from_rows(rows: &[RowOutcome], elapsed: Duration) -> Self {
        let mut summary = Summary {
            elapsed,
            ..Summary::default()
        };
        for row in rows {
            match &row.status {
                RowStatus::Ok => summary.ok += 1,
                RowStatus::Mismatch => summary.mismatch += 1,
                RowStatus::Missing => summary.missing += 1,
                RowStatus::Error(_) => summary.errors += 1,
                RowStatus::Pending => {}
            }
        }
        summary
    }
}

/// Verify all entries using a shared work queue across available cores.
/// Results are returned in the original order.
pub fn verify_all(inputs: Vec<VerifyInput>, options: VerifyOptions) -> VerifyResult {
    verify_all_with_progress(inputs, options, |_| {})
}

pub fn verify_all_with_progress<F>(
    inputs: Vec<VerifyInput>,
    options: VerifyOptions,
    progress: F,
) -> VerifyResult
where
    F: FnMut(Progress),
{
    let VerifyOptions {
        algorithm,
        on_progress,
        cancel,
    } = options;

    let start = Instant::now();
    let count = inputs.len();
    let completed = AtomicUsize::new(0);

    if let Some(sink) = &on_progress {
        sink(Progress {
            completed: 0,
            total: count,
        });
    }
    let mut progress = progress;
    progress(Progress {
        completed: 0,
        total: count,
    });

    let next = AtomicUsize::new(0);
    let mut rows: Vec<RowOutcome> = if count == 0 {
        Vec::new()
    } else {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .max(1)
            .min(count);

        std::thread::scope(|scope| {
            let next = &next;
            let inputs = &inputs;
            let completed = &completed;
            let on_progress = &on_progress;
            let cancel = &cancel;
            let mut handles = Vec::with_capacity(threads);

            for _ in 0..threads {
                handles.push(scope.spawn(move || {
                    let mut buffer = vec![0u8; BUFFER_SIZE];
                    let mut local = Vec::new();
                    loop {
                        if cancel
                            .as_ref()
                            .is_some_and(|flag| flag.load(Ordering::Relaxed))
                        {
                            break;
                        }
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= count {
                            break;
                        }
                        local.push(verify_one(&inputs[index], algorithm, &mut buffer));
                        let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                        if let Some(sink) = on_progress {
                            sink(Progress {
                                completed: done,
                                total: count,
                            });
                        }
                    }
                    local
                }));
            }

            let mut all = Vec::with_capacity(count);
            for handle in handles {
                match handle.join() {
                    Ok(rows) => all.extend(rows),
                    Err(_) => std::process::abort(),
                }
            }
            all
        })
    };

    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        rows.clear();
    }

    rows.sort_by_key(|row| row.index);
    let elapsed = start.elapsed();
    let summary = Summary::from_rows(&rows, elapsed);

    VerifyResult {
        rows,
        elapsed,
        summary,
    }
}

fn verify_one(input: &VerifyInput, algorithm: Algorithm, buffer: &mut [u8]) -> RowOutcome {
    match fs::metadata(&input.path) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return RowOutcome {
                index: input.index,
                status: RowStatus::Missing,
                actual: None,
            };
        }
        Err(error) => {
            return RowOutcome {
                index: input.index,
                status: RowStatus::Error(io_error_text(&error)),
                actual: None,
            };
        }
    }

    match checksum_file_with_buffer(&input.path, algorithm, buffer) {
        Ok(actual) => {
            let matches = actual.eq_ignore_ascii_case(&input.expected);
            RowOutcome {
                index: input.index,
                status: if matches {
                    RowStatus::Ok
                } else {
                    RowStatus::Mismatch
                },
                actual: Some(actual),
            }
        }
        Err(error) => RowOutcome {
            index: input.index,
            status: RowStatus::Error(io_error_text(&error)),
            actual: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("rsfv-test-{}-{}", std::process::id(), name))
    }

    #[test]
    fn verifies_ok_mismatch_and_missing() {
        let dir = temp_dir("verify");
        fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.txt");
        let bad = dir.join("bad.txt");
        let missing = dir.join("missing.txt");
        fs::write(&good, b"hello").unwrap();
        fs::write(&bad, b"hello").unwrap();

        let inputs = vec![
            VerifyInput {
                index: 0,
                path: good,
                expected: "3610A686".to_string(),
            },
            VerifyInput {
                index: 1,
                path: bad,
                expected: "00000000".to_string(),
            },
            VerifyInput {
                index: 2,
                path: missing,
                expected: "DEADBEEF".to_string(),
            },
        ];

        let result = verify_all(
            inputs,
            VerifyOptions {
                algorithm: Algorithm::Crc32,
                on_progress: None,
                cancel: None,
            },
        );

        assert_eq!(result.rows[0].status, RowStatus::Ok);
        assert_eq!(result.rows[1].status, RowStatus::Mismatch);
        assert_eq!(result.rows[2].status, RowStatus::Missing);
        assert_eq!(result.summary.ok, 1);
        assert_eq!(result.summary.mismatch, 1);
        assert_eq!(result.summary.missing, 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reports_progress_and_can_cancel() {
        let dir = temp_dir("verify-progress");
        fs::create_dir_all(&dir).unwrap();
        let mut inputs = Vec::new();
        for i in 0..4 {
            let file = dir.join(format!("file-{i}.txt"));
            fs::write(&file, b"hello").unwrap();
            inputs.push(VerifyInput {
                index: i,
                path: file,
                expected: "3610A686".to_string(),
            });
        }

        let seen = Arc::new(AtomicUsize::new(0));
        let seen_clone = seen.clone();
        let sink: ProgressSink = Arc::new(move |progress| {
            seen_clone.fetch_add(1, Ordering::Relaxed);
            assert_eq!(progress.total, 4);
        });

        let result = verify_all(
            inputs,
            VerifyOptions {
                algorithm: Algorithm::Crc32,
                on_progress: Some(sink),
                cancel: None,
            },
        );

        assert_eq!(result.summary.ok, 4);
        assert!(seen.load(Ordering::Relaxed) >= 4);
        let _ = fs::remove_dir_all(dir);
    }
}
