use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};

include!(concat!(env!("OUT_DIR"), "/asciiwm_scenes.rs"));

static RENDERER_BYTES: &[u8] = include_bytes!(env!("ASCIIWM_RENDERER_PATH"));
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dirs::home_dir;

#[derive(Debug, Clone)]
pub struct AsciiFrame {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<u32>,
}

#[derive(Debug)]
enum AsciiCmd {
    Resize(u32, u32),
    Stop,
}

pub struct AsciiWm {
    child: Child,
    cmd_tx: mpsc::Sender<AsciiCmd>,
    handle: Option<thread::JoinHandle<()>>,
    frame: Arc<Mutex<AsciiFrame>>,
    alive: Arc<AtomicBool>,
    grid: Mutex<(usize, usize)>,
    pub scene: String,
    pub auto_cycle: u64,
    pub scene_started: Instant,
}

impl AsciiWm {
    pub fn spawn(
        scene: &str,
        cols: usize,
        rows: usize,
        levels: Arc<Mutex<Vec<f32>>>,
        command: &str,
        auto_cycle: u64,
    ) -> Result<Self, String> {
        let path = resolve_command(command);
        let mut child = Command::new(&path)
            .arg(scene)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot run {path}: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("asciiwm gave no stdin")?;
        let stdout = child.stdout.take().ok_or("asciiwm gave no stdout")?;
        let mut reader = std::io::BufReader::new(stdout);

        let frame = Arc::new(Mutex::new(AsciiFrame {
            cols,
            rows,
            cells: vec![0; cols * rows],
        }));
        let alive = Arc::new(AtomicBool::new(true));

        // Initial size.
        if writeln!(stdin, "S {} {}", cols * 7, rows * 12).is_err()
            || stdin.flush().is_err()
            || !read_frame(&mut reader, &frame)
        {
            let _ = child.kill();
            return Err(format!("asciiwm {path} did not answer S"));
        }

        let (tx, rx) = mpsc::channel();
        let frame_t = Arc::clone(&frame);
        let alive_t = Arc::clone(&alive);
        let levels_t = Arc::clone(&levels);
        let scene_t = scene.to_string();

        let handle = thread::spawn(move || {
            worker(
                &mut stdin,
                &mut reader,
                rx,
                frame_t,
                alive_t,
                levels_t,
                scene_t,
            );
            let _ = stdin;
            let _ = reader;
        });

        Ok(AsciiWm {
            child,
            cmd_tx: tx,
            handle: Some(handle),
            frame,
            alive,
            grid: Mutex::new((cols, rows)),
            scene: scene.to_string(),
            auto_cycle,
            scene_started: Instant::now(),
        })
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub fn frame(&self) -> Arc<AsciiFrame> {
        // Return a clone of the inner data wrapped in Arc by re-locking.
        let guard = self.frame.lock().unwrap_or_else(|p| p.into_inner());
        Arc::new(AsciiFrame {
            cols: guard.cols,
            rows: guard.rows,
            cells: guard.cells.clone(),
        })
    }

    pub fn resize(&self, cols: usize, rows: usize) {
        let mut grid = self.grid.lock().unwrap_or_else(|p| p.into_inner());
        if *grid == (cols, rows) {
            return;
        }
        *grid = (cols, rows);
        let _ = self.cmd_tx.send(AsciiCmd::Resize(cols as u32, rows as u32));
    }
}

impl Drop for AsciiWm {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(AsciiCmd::Stop);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn worker(
    stdin: &mut impl Write,
    reader: &mut impl Read,
    rx: mpsc::Receiver<AsciiCmd>,
    frame: Arc<Mutex<AsciiFrame>>,
    alive: Arc<AtomicBool>,
    levels: Arc<Mutex<Vec<f32>>>,
    _scene: String,
) {
    let mut phase = 0.0f64;
    let mut prev_bass = 0.0f32;
    let mut pulse = 0.0f32;
    let mut smooth_energy = 0.0f32;
    let mut prev_instant = Instant::now();
    let mut first = true;

    loop {
        // Handle control commands first.
        match rx.try_recv() {
            Ok(AsciiCmd::Stop) => break,
            Ok(AsciiCmd::Resize(w, h)) => {
                if writeln!(stdin, "S {} {}", w as usize * 7, h as usize * 12).is_ok()
                    && stdin.flush().is_ok()
                    && read_frame(reader, &frame)
                {
                    continue;
                } else {
                    alive.store(false, Ordering::Relaxed);
                    break;
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => break,
            Err(mpsc::TryRecvError::Empty) => {}
        }

        let now = Instant::now();
        let dt = if first {
            first = false;
            0.033
        } else {
            now.saturating_duration_since(prev_instant)
                .as_secs_f64()
                .clamp(0.001, 0.1)
        };
        prev_instant = now;

        let lvl = levels.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let bands = bands_from_levels(&lvl);
        let bass = bands[0];
        let mids = bands[1];
        let highs = bands[2];
        let energy = bass * 0.55 + mids * 0.30 + highs * 0.15;

        pulse *= (-dt as f32 * 3.2).exp();
        if bass > prev_bass + 0.12 && bass > 0.35 {
            pulse = 1.0;
        }
        prev_bass = bass;

        let k = (1.0 - (-dt as f32 * 9.0).exp()).clamp(0.0, 1.0);
        smooth_energy += (energy - smooth_energy) * k;
        let e = smooth_energy as f64;

        phase += dt * (0.6 + 1.4 * e);

        let r = 0.15 + 0.35 * bass as f64;
        let wob = 0.12 * highs as f64;
        let mut x = 0.5
            + r * phase.sin()
            + wob * (phase * 3.7).sin()
            + pulse as f64 * 0.15 * (phase * 5.0).sin();
        let mut y = 0.5
            + r * 0.8 * (phase * 1.2).cos()
            + wob * (phase * 2.9).cos()
            + pulse as f64 * 0.12 * (phase * 4.0).cos();
        x = x.clamp(0.0, 1.0);
        y = y.clamp(0.0, 1.0);

        if writeln!(stdin, "P {:.4} {:.4}", x, y).is_ok() && stdin.flush().is_ok() {
            if !read_frame(reader, &frame) {
                alive.store(false, Ordering::Relaxed);
                break;
            }
        } else {
            alive.store(false, Ordering::Relaxed);
            break;
        }

        thread::sleep(Duration::from_millis(33));
    }
}

fn read_frame<R: Read>(reader: &mut R, frame: &Arc<Mutex<AsciiFrame>>) -> bool {
    let mut header = [0u8; 24];
    if reader.read_exact(&mut header).is_err() {
        return false;
    }
    let mut vals = [0i32; 6];
    for i in 0..6 {
        vals[i] = i32::from_le_bytes(header[i * 4..i * 4 + 4].try_into().unwrap());
    }
    let cols = vals[0];
    let rows = vals[1];
    let first = vals[2];
    let count = vals[3];
    if cols <= 0 || rows <= 0 || first < 0 || count < 0 || first + count > rows {
        return false;
    }
    let c = cols as usize;
    let r = rows as usize;
    let n = count as usize * c;
    let mut bytes = vec![0u8; n * 4];
    if reader.read_exact(&mut bytes).is_err() {
        return false;
    }
    let mut guard = frame.lock().unwrap_or_else(|p| p.into_inner());
    if guard.cols != c || guard.rows != r {
        guard.cols = c;
        guard.rows = r;
        guard.cells = vec![0; c * r];
    }
    let cols = guard.cols;
    let rows = guard.rows;
    for ri in 0..count as usize {
        let row = first as usize + ri;
        if row >= rows {
            break;
        }
        let src = ri * c * 4;
        for ci in 0..c {
            let off = src + ci * 4;
            let idx = row * cols + ci;
            guard.cells[idx] = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
        }
    }
    true
}

fn bands_from_levels(levels: &[f32]) -> [f32; 3] {
    if levels.is_empty() {
        return [0.0; 3];
    }
    let third = (levels.len() / 3).max(1);
    let avg = |from: usize, to: usize| -> f32 {
        let slice = &levels[from.min(levels.len())..to.min(levels.len())];
        if slice.is_empty() {
            return 0.0;
        }
        let sum: f32 = slice
            .iter()
            .map(|v| {
                if v.is_finite() {
                    v.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            })
            .sum();
        sum / slice.len() as f32
    };
    [
        avg(0, third),
        avg(third, 2 * third),
        avg(2 * third, levels.len()),
    ]
}

pub fn ensure_renderer_binary() -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let cache_base = std::env::var("XDG_CACHE_HOME")
        .ok()
        .map(std::path::PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".cache")))?;
    let dir = cache_base.join("drift");
    let path = dir.join("asciiwm-renderer");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() == RENDERER_BYTES.len() as u64 && meta.permissions().mode() & 0o111 != 0 {
            return Some(path.to_string_lossy().to_string());
        }
    }
    std::fs::create_dir_all(&dir).ok()?;
    let tmp = dir.join("asciiwm-renderer.tmp");
    {
        let mut f = std::fs::File::create(&tmp).ok()?;
        use std::io::Write;
        f.write_all(RENDERER_BYTES).ok()?;
        f.flush().ok()?;
    }
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).ok()?;
    std::fs::rename(&tmp, &path).ok()?;
    Some(path.to_string_lossy().to_string())
}

/// Renderer grid for a terminal of `cols` x `rows` character cells.
///
/// The scenes are drawn for 7:12 character cells; the Plasma wallpaper always
/// uses that pitch, so its pictures keep their designed proportions. Terminal
/// cells are usually narrower for their height, so we ask the renderer for a
/// finer grid with the terminal's true aspect and downsample it to cells in
/// `draw_trip`. Two renderer rows/columns per terminal row also keeps thin
/// details (like the highway car's roof edge) from falling between rows.
pub fn scene_grid(cols: usize, rows: usize) -> (usize, usize) {
    let px = ratatui::crossterm::terminal::window_size()
        .ok()
        .map(|w| (w.width as usize, w.height as usize));
    scene_grid_for(cols, rows, px)
}

fn scene_grid_for(cols: usize, rows: usize, px: Option<(usize, usize)>) -> (usize, usize) {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let sy = match px {
        Some((w, h)) if w > 0 && h > 0 => {
            let cell_w = w as f64 / cols as f64;
            let cell_h = h as f64 / rows as f64;
            ((cell_h * 7.0) / (cell_w * 12.0)).clamp(0.5, 3.0)
        }
        _ => 1.0,
    };
    let base_cols = cols as f64 / sy;
    let base_rows = rows as f64;
    let cap = 160_000.0;
    let k = 2.0f64.min((cap / (base_cols * base_rows)).sqrt()).max(1.0);
    let vrows = ((base_rows * k).round() as usize).max(2);
    let vcols = ((base_cols * k).round() as usize).max(4);
    (vcols, vrows)
}

fn resolve_command(command: &str) -> String {
    let c = command.trim();
    if !c.is_empty() {
        return c.to_string();
    }
    if let Some(p) = ensure_renderer_binary() {
        return p;
    }
    // Backward-compat fallback for machines with the Plasma plugin installed.
    let home = home_dir().unwrap_or_default();
    let base = home
        .join(".local/share/plasma/wallpapers/io.github.dmitthedazed.asciiwm/contents/ui/native");
    let v3 = base.join("asciiwm-renderer-v3");
    if v3.exists() {
        return v3.to_string_lossy().to_string();
    }
    base.join("asciiwm-renderer").to_string_lossy().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_grid_keeps_scene_aspect_and_supersamples() {
        // 250x45 terminal with 11x24 px cells: 7:12 cells would need ~1.285
        // renderer rows per terminal row, so 2x supersampling gives 389x90.
        let (c, r) = scene_grid_for(250, 45, Some((2754, 1092)));
        assert_eq!((c, r), (389, 90));
        // Without pixel metrics it falls back to a plain 2x grid.
        assert_eq!(scene_grid_for(80, 24, None), (160, 48));
        assert_eq!(scene_grid_for(80, 24, Some((0, 0))), (160, 48));
        // Small terminals stay valid for the renderer.
        let (c, r) = scene_grid_for(1, 1, Some((11, 24)));
        assert!(c >= 4 && r >= 2);
    }

    #[test]
    fn bands_split() {
        let levels: Vec<f32> = (0..30).map(|i| i as f32 / 30.0).collect();
        let [b, m, h] = bands_from_levels(&levels);
        assert!(b < m && m < h);
        assert_eq!(bands_from_levels(&[]), [0.0; 3]);
    }

    #[test]
    fn spawns_renderer_and_reads_frame() {
        let levels = std::sync::Arc::new(std::sync::Mutex::new(vec![0.5f32; 32]));
        let a = AsciiWm::spawn("dragon", 40, 20, levels, "", 0).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(a.alive());
        let f = a.frame();
        assert_eq!(f.cols, 40);
        assert_eq!(f.rows, 20);
        assert_eq!(f.cells.len(), 40 * 20);
        assert!(f.cells.iter().any(|c| *c != 0));
        let mut colors = std::collections::HashSet::new();
        for v in &f.cells {
            colors.insert(((v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff));
        }
        println!("RUST_FRAME distinct colors: {}", colors.len());
        println!("RUST_FRAME sample: {:?}", f.cells[5 * 40 + 10]);
    }

    #[test]
    fn embedded_scene_list_is_populated_and_contains_dragon() {
        assert!(!ASCIIWM_SCENES.is_empty());
        assert!(ASCIIWM_SCENES.contains(&"dragon"));
        // sorted? build output is in source order; just check no dupes
        let mut sorted = ASCIIWM_SCENES.to_vec();
        sorted.sort();
        // allow either order; just ensure count matches unique count
        let mut uniq = ASCIIWM_SCENES.to_vec();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), ASCIIWM_SCENES.len());
    }

    #[test]
    fn ensure_renderer_binary_extracts_and_is_idempotent() {
        let p1 = ensure_renderer_binary().expect("extract");
        let p2 = ensure_renderer_binary().expect("reuse");
        assert_eq!(p1, p2);
        assert!(std::path::Path::new(&p1).exists());
    }

    #[test]
    fn spawn_rejects_unknown_scene() {
        let levels = std::sync::Arc::new(std::sync::Mutex::new(vec![0.5f32; 32]));
        let r = AsciiWm::spawn("not-a-real-scene", 40, 20, levels, "", 0);
        assert!(r.is_err());
    }
}
