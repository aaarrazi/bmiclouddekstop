const invoke = window.__TAURI__.core.invoke;

const els = {
  statusBadge: document.getElementById("status-badge"),
  envBanner: document.getElementById("env-banner"),
  envList: document.getElementById("env-list"),
  loginView: document.getElementById("login-view"),
  dashboardView: document.getElementById("dashboard-view"),
  btnLogin: document.getElementById("btn-login"),
  btnCancelLogin: document.getElementById("btn-cancel-login"),
  loginHint: document.getElementById("login-hint"),
  accountName: document.getElementById("account-name"),
  mountPoint: document.getElementById("mount-point"),
  transferInfo: document.getElementById("transfer-info"),
  errorInfo: document.getElementById("error-info"),
  cacheUsage: document.getElementById("cache-usage"),
  cachePath: document.getElementById("cache-path"),
  speedBadge: document.getElementById("speed-badge"),
  statActive: document.getElementById("stat-active"),
  statSuccess: document.getElementById("stat-success"),
  statFailed: document.getElementById("stat-failed"),
  activeTransfersSection: document.getElementById("active-transfers-section"),
  activeTransfersList: document.getElementById("active-transfers-list"),
  recentTransfersList: document.getElementById("recent-transfers-list"),
  btnOpenDrive: document.getElementById("btn-open-drive"),
  btnToggleMount: document.getElementById("btn-toggle-mount"),
  btnClearCache: document.getElementById("btn-clear-cache"),
  btnLogout: document.getElementById("btn-logout"),
  toast: document.getElementById("toast"),
};

let currentConfig = null;
let currentStatus = null;
let toastTimer = null;

function showToast(message) {
  els.toast.textContent = message;
  els.toast.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => els.toast.classList.add("hidden"), 3500);
}

function formatBytes(bytes) {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return `${value.toFixed(value >= 10 || idx < 2 ? 0 : 1)} ${units[idx]}`;
}

function formatTime(iso) {
  if (!iso) return "";
  const dt = new Date(iso);
  if (Number.isNaN(dt.getTime())) return "";
  return dt.toLocaleTimeString("id-ID", { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

function renderConfig(cfg) {
  currentConfig = cfg;
  const loggedIn = Boolean(cfg.username);
  els.loginView.classList.toggle("hidden", loggedIn);
  els.dashboardView.classList.toggle("hidden", !loggedIn);

  if (loggedIn) {
    els.accountName.textContent = cfg.username;
  }
}

function renderActiveTransfers(items) {
  els.activeTransfersList.innerHTML = "";
  if (!items || items.length === 0) {
    els.activeTransfersSection.classList.add("hidden");
    return;
  }

  els.activeTransfersSection.classList.remove("hidden");
  for (const item of items) {
    const row = document.createElement("div");
    row.className = "sync-item";

    const top = document.createElement("div");
    top.className = "sync-item-top";

    const name = document.createElement("div");
    name.className = "sync-name";
    name.title = item.name;
    name.textContent = item.name;

    const pill = document.createElement("span");
    pill.className = "pill pill-active";
    pill.textContent = `${item.percentage}%`;

    top.append(name, pill);

    const meta = document.createElement("div");
    meta.className = "sync-meta";
    meta.textContent = `${formatBytes(item.bytes)} / ${formatBytes(item.size)} · ${formatBytes(item.speedBytesPerSec)}/s`;

    const track = document.createElement("div");
    track.className = "progress-track";
    const fill = document.createElement("div");
    fill.className = "progress-fill";
    fill.style.width = `${Math.min(100, Math.max(0, item.percentage))}%`;
    track.appendChild(fill);

    row.append(top, meta, track);
    els.activeTransfersList.appendChild(row);
  }
}

function renderRecentTransfers(items) {
  els.recentTransfersList.innerHTML = "";
  if (!items || items.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty-state";
    empty.textContent = "Belum ada aktivitas sinkronisasi.";
    els.recentTransfersList.appendChild(empty);
    return;
  }

  for (const item of items) {
    const row = document.createElement("div");
    row.className = "sync-item";

    const top = document.createElement("div");
    top.className = "sync-item-top";

    const name = document.createElement("div");
    name.className = "sync-name";
    name.title = item.name;
    name.textContent = item.name;

    const pill = document.createElement("span");
    pill.className = `pill ${item.succeeded ? "pill-ok" : "pill-fail"}`;
    pill.textContent = item.succeeded ? "Berhasil" : "Gagal";

    top.append(name, pill);

    const meta = document.createElement("div");
    meta.className = "sync-meta";
    const timeStr = formatTime(item.completedAt);
    const sizeInfo =
      item.bytes > 0 && item.size > 0 && item.bytes < item.size
        ? `${formatBytes(item.bytes)} di-stream dari ${formatBytes(item.size)}`
        : formatBytes(item.bytes || item.size);
    meta.textContent = timeStr ? `${sizeInfo} · ${timeStr}` : sizeInfo;

    row.append(top, meta);

    if (!item.succeeded && item.error) {
      const errEl = document.createElement("div");
      errEl.className = "sync-error";
      errEl.textContent = item.error;
      row.appendChild(errEl);
    }

    els.recentTransfersList.appendChild(row);
  }
}

function renderStatus(st) {
  currentStatus = st;

  if (st.mounted) {
    els.statusBadge.textContent = `Aktif (${st.mountPoint})`;
    els.statusBadge.className = "badge badge-online";
  } else if (st.reconnecting) {
    els.statusBadge.textContent = `Menyambung ulang (#${st.reconnectAttempts})`;
    els.statusBadge.className = "badge badge-reconnecting";
  } else {
    els.statusBadge.textContent = "Terhenti";
    els.statusBadge.className = "badge badge-offline";
  }

  els.mountPoint.textContent = st.mountPoint;
  els.btnOpenDrive.disabled = !st.mounted;
  els.btnToggleMount.textContent = st.mounted || st.reconnecting ? "Putuskan" : "Hubungkan";

  els.cacheUsage.textContent = `${formatBytes(st.cacheUsedBytes)} / 10 GB`;
  els.cachePath.textContent = st.cacheDir;

  els.speedBadge.textContent = st.mounted ? `${formatBytes(st.speedBytesPerSec)}/s` : "0 B/s";
  els.statActive.textContent = String(st.transfersActive || 0);
  els.statSuccess.textContent = String(st.transfersSucceeded || 0);
  els.statFailed.textContent = String(st.transfersFailed || 0);

  if (st.mounted && (st.transfersActive > 0 || st.uploadsInProgress > 0 || st.uploadsQueued > 0)) {
    const parts = [];
    if (st.transfersActive > 0) parts.push(`${st.transfersActive} transfer aktif`);
    if (st.uploadsQueued > 0) parts.push(`${st.uploadsQueued} antre upload`);
    els.transferInfo.textContent = `Menyinkronkan (${parts.join(", ")}) · ${formatBytes(st.speedBytesPerSec)}/s`;
  } else if (st.mounted) {
    els.transferInfo.textContent = "Drive virtual terhubung dan siap digunakan.";
  } else if (st.reconnecting) {
    els.transferInfo.textContent = `Koneksi terputus. Mencoba menyambung ulang otomatis (percobaan #${st.reconnectAttempts})...`;
  } else {
    els.transferInfo.textContent = "Drive belum terhubung.";
  }

  if (st.lastError) {
    els.errorInfo.textContent = st.lastError;
    els.errorInfo.classList.remove("hidden");
  } else {
    els.errorInfo.classList.add("hidden");
  }

  renderActiveTransfers(st.activeTransfers);
  renderRecentTransfers(st.recentTransfers);
}

async function refreshEnvironment() {
  const env = await invoke("get_environment");
  const missing = [];
  if (!env.winfspInstalled) {
    missing.push("WinFsp belum terpasang (diperlukan untuk membuat drive virtual di Windows).");
  }
  if (!env.rcloneFound) {
    missing.push("rclone.exe belum ditemukan.");
  }

  els.envList.innerHTML = "";
  for (const item of missing) {
    const li = document.createElement("li");
    li.textContent = item;
    els.envList.appendChild(li);
  }
  els.envBanner.classList.toggle("hidden", missing.length === 0);
}

async function refreshStatus() {
  try {
    const st = await invoke("get_status");
    renderStatus(st);
  } catch (err) {
    showToast(String(err));
  }
}

els.btnLogin.addEventListener("click", async () => {
  els.btnLogin.disabled = true;
  els.btnCancelLogin.classList.remove("hidden");
  els.loginHint.classList.remove("hidden");
  try {
    const cfg = await invoke("start_login");
    renderConfig(cfg);
    await refreshStatus();
    showToast("Berhasil masuk ke BMI Cloud Dekstop.");
  } catch (err) {
    showToast(String(err));
  } finally {
    els.btnLogin.disabled = false;
    els.btnCancelLogin.classList.add("hidden");
    els.loginHint.classList.add("hidden");
  }
});

els.btnCancelLogin.addEventListener("click", async () => {
  await invoke("cancel_login");
});

els.btnToggleMount.addEventListener("click", async () => {
  els.btnToggleMount.disabled = true;
  try {
    const shouldStop = currentStatus?.mounted || currentStatus?.reconnecting;
    const st = shouldStop ? await invoke("unmount_drive") : await invoke("mount_drive");
    renderStatus(st);
    showToast(st.mounted ? `Drive ${st.mountPoint} terhubung.` : "Drive diputuskan.");
  } catch (err) {
    showToast(String(err));
  } finally {
    els.btnToggleMount.disabled = false;
  }
});

els.btnOpenDrive.addEventListener("click", async () => {
  try {
    await invoke("open_drive");
  } catch (err) {
    showToast(String(err));
  }
});

els.btnClearCache.addEventListener("click", async () => {
  els.btnClearCache.disabled = true;
  try {
    const st = await invoke("clear_cache");
    renderStatus(st);
    showToast("Cache lokal berhasil dibersihkan.");
  } catch (err) {
    showToast(String(err));
  } finally {
    els.btnClearCache.disabled = false;
  }
});

els.btnLogout.addEventListener("click", async () => {
  try {
    const cfg = await invoke("logout");
    renderConfig(cfg);
    await refreshStatus();
    showToast("Berhasil logout.");
  } catch (err) {
    showToast(String(err));
  }
});

async function init() {
  const cfg = await invoke("get_config");
  renderConfig(cfg);
  await refreshEnvironment();
  await refreshStatus();
  setInterval(refreshStatus, 2000);
}

init();
