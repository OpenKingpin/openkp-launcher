use crate::config::Channel;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Deserialize)]
pub struct PlatformAsset {
    pub binary_url: String,
    #[serde(default)]
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionManifest {
    pub revision: u64,
    pub version: String,
    pub windows_x64: Option<PlatformAsset>,
    pub linux_x86_64: Option<PlatformAsset>,
}

impl VersionManifest {
    pub fn current_platform_asset(&self) -> Option<&PlatformAsset> {
        if cfg!(target_os = "windows") {
            self.windows_x64.as_ref()
        } else if cfg!(target_os = "linux") {
            self.linux_x86_64.as_ref()
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    UpdateAvailable,
    Downloading,
    ReadyToPlay,
    Offline(String),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct UpdateState {
    pub phase: UpdatePhase,
    pub remote_revision: Option<u64>,
    pub remote_version: Option<String>,
    pub download_url: Option<String>,
    pub expected_sha256: Option<String>,
    pub bytes_downloaded: u64,
    pub bytes_total: u64,
    pub completed_revision: Option<(u64, String)>,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            phase: UpdatePhase::Idle,
            remote_revision: None,
            remote_version: None,
            download_url: None,
            expected_sha256: None,
            bytes_downloaded: 0,
            bytes_total: 0,
            completed_revision: None,
        }
    }
}

pub struct UpdaterHandle {
    pub state: Arc<Mutex<UpdateState>>,
    cancel_flag: Arc<AtomicBool>,
}

impl UpdaterHandle {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(UpdateState::default())),
            cancel_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn snapshot(&self) -> UpdateState {
        self.state.lock().unwrap().clone()
    }

    pub fn take_completed_revision(&self) -> Option<(u64, String)> {
        let mut guard = self.state.lock().unwrap();
        guard.completed_revision.take()
    }

    pub fn cancel(&self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
    }

    pub fn check(
        &self,
        channel: Channel,
        installed_rev: u64,
        binary_exists: bool,
        egui_ctx: eframe::egui::Context,
    ) {
        {
            let mut st = self.state.lock().unwrap();
            if matches!(st.phase, UpdatePhase::Checking | UpdatePhase::Downloading) {
                return;
            }
            st.phase = UpdatePhase::Checking;
        }
        egui_ctx.request_repaint();

        let state = Arc::clone(&self.state);
        std::thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(10))
                .timeout_read(Duration::from_secs(15))
                .build();

            let resp = agent
                .get(channel.manifest_url())
                .set("User-Agent", "openkp-launcher/0.1.0")
                .call();

            let mut st = state.lock().unwrap();
            match resp {
                Ok(r) => match r.into_json::<VersionManifest>() {
                    Ok(manifest) => {
                        if let Some(asset) = manifest.current_platform_asset() {
                            st.remote_revision = Some(manifest.revision);
                            st.remote_version = Some(manifest.version.clone());
                            st.download_url = Some(asset.binary_url.clone());
                            st.expected_sha256 = if asset.sha256.is_empty() {
                                None
                            } else {
                                Some(asset.sha256.clone())
                            };

                            if !binary_exists || manifest.revision > installed_rev {
                                st.phase = UpdatePhase::UpdateAvailable;
                            } else {
                                st.phase = UpdatePhase::UpToDate;
                            }
                        } else {
                            st.phase = UpdatePhase::Error(
                                "No binary available for this OS in manifest.".to_string(),
                            );
                        }
                    }
                    Err(e) => {
                        st.phase = UpdatePhase::Error(format!("Invalid manifest JSON: {e}"));
                    }
                },
                Err(e) => {
                    if binary_exists {
                        st.phase = UpdatePhase::Offline(format!("Offline ({e})"));
                    } else {
                        st.phase = UpdatePhase::Error(format!("Failed to fetch release info: {e}"));
                    }
                }
            }
            drop(st);
            egui_ctx.request_repaint();
        });
    }

    pub fn download_and_install(
        &self,
        dest_path: PathBuf,
        launch_after: bool,
        egui_ctx: eframe::egui::Context,
        on_ready_launch: Arc<AtomicBool>,
    ) {
        let (url, expected_sha, rev, ver) = {
            let mut st = self.state.lock().unwrap();
            if matches!(st.phase, UpdatePhase::Downloading) {
                return;
            }
            let Some(url) = st.download_url.clone() else {
                st.phase = UpdatePhase::Error("Missing download URL.".to_string());
                return;
            };
            let expected_sha = st.expected_sha256.clone();
            let rev = st.remote_revision.unwrap_or(0);
            let ver = st.remote_version.clone().unwrap_or_default();
            st.phase = UpdatePhase::Downloading;
            st.bytes_downloaded = 0;
            st.bytes_total = 0;
            (url, expected_sha, rev, ver)
        };

        self.cancel_flag.store(false, Ordering::Relaxed);
        on_ready_launch.store(launch_after, Ordering::Relaxed);
        egui_ctx.request_repaint();

        let state = Arc::clone(&self.state);
        let cancel_flag = Arc::clone(&self.cancel_flag);

        std::thread::spawn(move || {
            let result = perform_download(
                &url,
                expected_sha.as_deref(),
                &dest_path,
                &state,
                &cancel_flag,
                &egui_ctx,
            );

            let mut st = state.lock().unwrap();
            match result {
                Ok(()) => {
                    st.completed_revision = Some((rev, ver));
                    st.phase = UpdatePhase::ReadyToPlay;
                }
                Err(DownloadError::Cancelled) => {
                    on_ready_launch.store(false, Ordering::Relaxed);
                    st.phase = UpdatePhase::UpdateAvailable;
                }
                Err(DownloadError::Failed(msg)) => {
                    on_ready_launch.store(false, Ordering::Relaxed);
                    st.phase = UpdatePhase::Error(msg);
                }
            }
            drop(st);
            egui_ctx.request_repaint();
        });
    }
}

enum DownloadError {
    Cancelled,
    Failed(String),
}

fn perform_download(
    url: &str,
    expected_sha256: Option<&str>,
    dest_path: &PathBuf,
    state: &Arc<Mutex<UpdateState>>,
    cancel_flag: &Arc<AtomicBool>,
    egui_ctx: &eframe::egui::Context,
) -> Result<(), DownloadError> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| DownloadError::Failed(format!("Cannot create directory: {e}")))?;
    }

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build();

    let resp = agent
        .get(url)
        .set("User-Agent", "openkp-launcher/0.1.0")
        .call()
        .map_err(|e| DownloadError::Failed(format!("Download request failed: {e}")))?;

    let total: u64 = resp
        .header("Content-Length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    {
        let mut st = state.lock().unwrap();
        st.bytes_total = total;
    }
    egui_ctx.request_repaint();

    let temp_path = dest_path.with_extension("new");
    let mut file = File::create(&temp_path)
        .map_err(|e| DownloadError::Failed(format!("Cannot write temp file: {e}")))?;

    let mut reader = resp.into_reader();
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(&temp_path);
            return Err(DownloadError::Cancelled);
        }

        let n = reader.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(&temp_path);
            DownloadError::Failed(format!("Read error during download: {e}"))
        })?;

        if n == 0 {
            break;
        }

        file.write_all(&buf[..n]).map_err(|e| {
            let _ = fs::remove_file(&temp_path);
            DownloadError::Failed(format!("Write error: {e}"))
        })?;
        hasher.update(&buf[..n]);
        downloaded += n as u64;

        {
            let mut st = state.lock().unwrap();
            st.bytes_downloaded = downloaded;
        }
        egui_ctx.request_repaint();
    }

    file.flush()
        .map_err(|e| DownloadError::Failed(format!("Flush error: {e}")))?;
    drop(file);

    if let Some(expected) = expected_sha256 {
        let actual = format!("{:x}", hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&temp_path);
            return Err(DownloadError::Failed(
                "SHA-256 checksum mismatch on downloaded binary.".to_string(),
            ));
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&temp_path, perms)
            .map_err(|e| DownloadError::Failed(format!("chmod failed: {e}")))?;
    }

    if dest_path.exists() {
        let old_path = dest_path.with_extension("old");
        let _ = fs::remove_file(&old_path);
        fs::rename(dest_path, &old_path)
            .map_err(|e| DownloadError::Failed(format!("Failed to backup old binary: {e}")))?;
        if let Err(e) = fs::rename(&temp_path, dest_path) {
            let _ = fs::rename(&old_path, dest_path);
            return Err(DownloadError::Failed(format!("Failed to install binary: {e}")));
        }
        let _ = fs::remove_file(&old_path);
    } else {
        fs::rename(&temp_path, dest_path)
            .map_err(|e| DownloadError::Failed(format!("Failed to move binary into place: {e}")))?;
    }

    Ok(())
}
