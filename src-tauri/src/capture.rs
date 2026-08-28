use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub trait ScreenshotSource: Send + Sync + 'static {
    fn capture(&self) -> Option<Vec<u8>>;
}

#[derive(Clone, Default)]
pub struct RealScreenshotSource;

impl ScreenshotSource for RealScreenshotSource {
    fn capture(&self) -> Option<Vec<u8>> {
        let monitors = xcap::Monitor::all().ok()?;
        let monitor = monitors.into_iter().next()?;
        let rgba_img = monitor.capture_image().ok()?;
        let scaled = image::DynamicImage::ImageRgba8(rgba_img).resize(
            1280,
            720,
            image::imageops::FilterType::Triangle,
        );
        let rgb_img = scaled.to_rgb8();

        let mut buf = Cursor::new(Vec::new());
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 70);
        enc.encode(
            rgb_img.as_raw(),
            rgb_img.width(),
            rgb_img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .ok()?;
        Some(buf.into_inner())
    }
}

#[derive(Clone)]
pub struct FakeScreenshotSource {
    frames: Arc<Vec<Vec<u8>>>,
    counter: Arc<AtomicU64>,
}

impl FakeScreenshotSource {
    pub fn new(frames: Vec<Vec<u8>>) -> Self {
        Self {
            frames: Arc::new(frames),
            counter: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn capture_count(&self) -> usize {
        self.counter.load(Ordering::SeqCst) as usize
    }
}

impl ScreenshotSource for FakeScreenshotSource {
    fn capture(&self) -> Option<Vec<u8>> {
        let index = self.counter.fetch_add(1, Ordering::SeqCst) as usize;
        let frame = self.frames.get(index).or_else(|| self.frames.last())?;
        Some(frame.clone())
    }
}

#[derive(Debug)]
pub struct CaptureWorker {
    control: Arc<(Mutex<WorkerControl>, Condvar)>,
    handle: Option<JoinHandle<Result<(), String>>>,
}

#[derive(Debug, Default)]
struct WorkerControl {
    paused: bool,
    stopped: bool,
}

impl CaptureWorker {
    pub fn start(screenshots_dir: PathBuf, interval: Duration) -> Result<Self, String> {
        Self::spawn(screenshots_dir, interval, RealScreenshotSource)
    }

    pub fn start_for_test<T>(screenshots_dir: PathBuf, interval: Duration, source: T) -> Self
    where
        T: ScreenshotSource,
    {
        Self::spawn(screenshots_dir, interval, source).expect("capture worker should start")
    }

    fn spawn<T>(screenshots_dir: PathBuf, interval: Duration, source: T) -> Result<Self, String>
    where
        T: ScreenshotSource,
    {
        std::fs::create_dir_all(&screenshots_dir)
            .map_err(|error| format!("failed to create screenshots dir: {error}"))?;

        let control = Arc::new((Mutex::new(WorkerControl::default()), Condvar::new()));
        let thread_control = control.clone();

        let handle = thread::spawn(move || {
            let mut index = count_capture_files(&screenshots_dir)? as u64;
            loop {
                {
                    let (lock, cvar) = &*thread_control;
                    let mut state = lock.lock().unwrap();
                    while state.paused && !state.stopped {
                        state = cvar.wait(state).unwrap();
                    }
                    if state.stopped {
                        break;
                    }
                }

                if let Some(bytes) = source.capture() {
                    index += 1;
                    let filename = format!("capture-{index:04}.jpg");
                    std::fs::write(screenshots_dir.join(filename), bytes)
                        .map_err(|error| format!("failed to write screenshot: {error}"))?;
                }

                let (lock, cvar) = &*thread_control;
                let state = lock.lock().unwrap();
                if state.stopped {
                    break;
                }
                let _ = cvar.wait_timeout(state, interval).unwrap();
            }
            Ok(())
        });

        Ok(Self {
            control,
            handle: Some(handle),
        })
    }

    pub fn pause(&self) {
        let (lock, _) = &*self.control;
        let mut state = lock.lock().unwrap();
        state.paused = true;
    }

    pub fn resume(&self) {
        let (lock, cvar) = &*self.control;
        let mut state = lock.lock().unwrap();
        state.paused = false;
        cvar.notify_all();
    }

    pub fn stop(mut self) -> Result<(), String> {
        let (lock, cvar) = &*self.control;
        let mut state = lock.lock().unwrap();
        state.stopped = true;
        state.paused = false;
        drop(state);
        cvar.notify_all();
        if let Some(handle) = self.handle.take() {
            handle
                .join()
                .map_err(|_| "capture thread panicked".to_string())??;
        }
        Ok(())
    }
}

pub fn count_capture_files(dir: &Path) -> Result<usize, String> {
    if !dir.exists() {
        return Ok(0);
    }

    let mut count = 0_usize;
    for entry in std::fs::read_dir(dir).map_err(|error| format!("read screenshots dir: {error}"))? {
        let path = entry
            .map_err(|error| format!("read screenshots entry: {error}"))?
            .path();
        if path.is_file() {
            count += 1;
        }
    }
    Ok(count)
}

pub fn load_capture_files(dir: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|error| format!("read screenshots dir: {error}"))? {
        let path = entry
            .map_err(|error| format!("read screenshots entry: {error}"))?
            .path();
        if !path.is_file() {
            continue;
        }
        let bytes =
            std::fs::read(&path).map_err(|error| format!("read screenshot bytes: {error}"))?;
        let relative = PathBuf::from("screenshots")
            .join(path.file_name().ok_or("missing screenshot filename")?);
        files.push((relative, bytes));
    }
    files.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(files)
}

pub fn load_capture_manifest_entries(
    dir: &Path,
) -> Result<Vec<(crate::types::ManifestScreenshot, Vec<u8>)>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|error| format!("read screenshots dir: {error}"))? {
        let path = entry
            .map_err(|error| format!("read screenshots entry: {error}"))?
            .path();
        if !path.is_file() {
            continue;
        }
        let metadata =
            std::fs::metadata(&path).map_err(|error| format!("stat screenshot: {error}"))?;
        let modified = metadata
            .modified()
            .map_err(|error| format!("modified screenshot: {error}"))?;
        let captured_at = chrono::DateTime::<chrono::Utc>::from(modified)
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let bytes =
            std::fs::read(&path).map_err(|error| format!("read screenshot bytes: {error}"))?;
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("missing screenshot filename")?;
        files.push((
            crate::types::ManifestScreenshot {
                file: format!("screenshots/{file_name}"),
                captured_at,
            },
            bytes,
        ));
    }
    files.sort_by(|left, right| left.0.file.cmp(&right.0.file));
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_returns_promptly_even_with_long_interval() {
        let temp = std::env::temp_dir().join("trackly-capture-stop-test");
        let _ = std::fs::remove_dir_all(&temp);

        let worker = CaptureWorker::start_for_test(
            temp,
            Duration::from_millis(500),
            FakeScreenshotSource::new(vec![b"capture".to_vec()]),
        );

        thread::sleep(Duration::from_millis(50));
        let started = std::time::Instant::now();
        worker.stop().unwrap();

        assert!(
            started.elapsed() < Duration::from_millis(200),
            "stop took {:?}",
            started.elapsed()
        );
    }
}
