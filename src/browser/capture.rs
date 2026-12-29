use super::{cdp::Connection, document::Frame};
use crate::{Result, tools::Call};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub struct Recording {
    path: String,
    start: Instant,
    frames: Vec<u8>,
    count: u32,
    limited: bool,
}

impl Recording {
    pub fn frame(&mut self, p: &Value) {
        if self.limited {
            return;
        }
        let Some(data) = p["data"].as_str() else {
            return;
        };
        if self.frames.len() + data.len() > 24 * 1024 * 1024
            || self.count >= 600
            || self.start.elapsed() > Duration::from_secs(60)
        {
            self.limited = true;
            return;
        }
        if STANDARD.decode_vec(data, &mut self.frames).is_ok() {
            self.count += 1;
        }
    }

    // The encoder only receives bounded JPEG bytes on stdin. It cannot choose
    // the output path. Delay writing the file until encoding has succeeded.
    fn encode(self, exe: PathBuf) -> Result<Vec<u8>> {
        const FAILED: &str = "Cannot encode viewport recording";
        let fps = (self.count as f64 / self.start.elapsed().as_secs_f64()).clamp(1., 60.);
        let mut child = Command::new(exe)
            .args([
                "-loglevel",
                "error",
                "-f",
                "image2pipe",
                "-framerate",
                &fps.to_string(),
                "-vcodec",
                "mjpeg",
                "-i",
                "pipe:0",
                "-an",
                "-vf",
                "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "frag_keyframe+empty_moov",
                "-f",
                "mp4",
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| FAILED)?;
        let mut stdin = child.stdin.take().ok_or(FAILED)?;
        let stdout = child.stdout.take().ok_or(FAILED)?;
        let input = std::thread::spawn(move || stdin.write_all(&self.frames));
        let output = std::thread::spawn(move || {
            let mut data = vec![];
            stdout
                .take(32 * 1024 * 1024 + 1)
                .read_to_end(&mut data)
                .map_err(|_| FAILED)?;
            Ok::<_, &'static str>(data)
        });
        let start = Instant::now();
        while child.try_wait().map_err(|_| FAILED)?.is_none() {
            if start.elapsed() > Duration::from_secs(20) {
                let _ = child.kill();
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let status = child.wait().map_err(|_| FAILED)?;
        input.join().map_err(|_| FAILED)?.map_err(|_| FAILED)?;
        let bytes = output.join().map_err(|_| FAILED)??;
        if !status.success() || bytes.is_empty() || bytes.len() > 32 * 1024 * 1024 {
            return Err(FAILED);
        }
        Ok(bytes)
    }
}

impl Connection {
    pub async fn capture(&self, id: &str, frame: &Frame, call: &Call<'_>) -> Result<Value> {
        let a = &call.args;
        let s = Some(id);
        let path = a["filePath"].as_str().unwrap_or("");
        if call.name != "screencast_stop"
            && self.access.path(path, true)?.try_exists().unwrap_or(true)
        {
            return Err("Select a new file");
        }
        if call.name == "take_heapsnapshot" {
            self.events
                .lock()
                .unwrap()
                .sessions
                .get_mut(id)
                .unwrap()
                .heap = Some(String::new());
            let result = self
                .send(
                    s,
                    "HeapProfiler.takeHeapSnapshot",
                    json!({"reportProgress":false}),
                )
                .await;
            let heap = self
                .events
                .lock()
                .unwrap()
                .sessions
                .get_mut(id)
                .unwrap()
                .heap
                .take();
            result?;
            let heap = heap
                .filter(|h| h.starts_with('{') && h.trim_end().ends_with('}'))
                .ok_or("Incomplete heap or larger than 32 MiB")?;
            if !self
                .frames_for(id)
                .await?
                .iter()
                .any(|f| f.id == frame.id && f.loader_id == frame.loader_id)
            {
                return Err("Document changed");
            }
            self.access.save(path, heap.as_bytes())?;
            return Ok(json!({"bytes":heap.len()}));
        }
        if call.name == "screencast_start" {
            if !path.ends_with(".mp4") || a["browserWindow"] == true {
                return Err("Provide an MP4 filename for a viewport capture");
            }
            {
                let mut events = self.events.lock().unwrap();
                if events.sessions.values().any(|s| s.recording.is_some()) {
                    return Err("Recording already active");
                }
                events.sessions.get_mut(id).unwrap().recording = Some(Recording {
                    path: path.to_string(),
                    start: Instant::now(),
                    count: 0,
                    frames: vec![],
                    limited: false,
                });
            }
            if let Err(err) = self
                .send(
                    s,
                    "Page.startScreencast",
                    json!({"format":"jpeg","quality":80,"maxWidth":1280,"maxHeight":720}),
                )
                .await
            {
                self.events
                    .lock()
                    .unwrap()
                    .sessions
                    .get_mut(id)
                    .unwrap()
                    .recording = None;
                return Err(err);
            }
            return Ok(json!({"started":true}));
        }
        self.send(s, "Page.stopScreencast", json!({})).await?;
        let rec = self
            .events
            .lock()
            .unwrap()
            .sessions
            .get_mut(id)
            .unwrap()
            .recording
            .take()
            .ok_or("No recording or navigation interrupted it")?;
        if rec.count == 0 {
            return Err("No viewport frames");
        }
        let dest = rec.path.clone();
        let info = json!({"frames":rec.count,"limited":rec.limited});
        let exe = self.access.encoder.clone().ok_or("Encoder unavailable")?;
        let data = tokio::task::spawn_blocking(move || rec.encode(exe))
            .await
            .map_err(|_| "Encoder failed")??;
        self.access.save(&dest, &data)?;
        Ok(info)
    }
}
