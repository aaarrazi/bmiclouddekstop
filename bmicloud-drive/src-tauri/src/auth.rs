use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const LOGIN_FLOW_USER_AGENT: &str = "BMI Cloud Dekstop/1.0";
const POLL_INTERVAL_SECS: u64 = 2;
const MAX_POLL_ATTEMPTS: usize = 150;

#[derive(Debug, Deserialize)]
struct LoginFlowInit {
    login: String,
    poll: LoginFlowPoll,
}

#[derive(Debug, Deserialize)]
struct LoginFlowPoll {
    token: String,
    endpoint: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginCredentials {
    pub login_name: String,
    pub app_password: String,
}

pub async fn run_nextcloud_login_flow(
    server_url: &str,
    cancel_flag: Arc<AtomicBool>,
) -> Result<LoginCredentials, String> {
    cancel_flag.store(false, Ordering::SeqCst);

    let client = reqwest::Client::builder()
        .user_agent(LOGIN_FLOW_USER_AGENT)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Gagal membuat HTTP client: {e}"))?;

    let init_url = format!("{}/index.php/login/v2", server_url.trim_end_matches('/'));
    let response = client
        .post(&init_url)
        .send()
        .await
        .map_err(|e| format!("Tidak dapat terhubung ke server BMI Cloud ({init_url}): {e}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "Server BMI Cloud mengembalikan status {} saat memulai login.",
            response.status()
        ));
    }

    let flow: LoginFlowInit = response
        .json()
        .await
        .map_err(|e| format!("Respons Login Flow v2 tidak valid: {e}"))?;

    open::that(&flow.login)
        .map_err(|e| format!("Gagal membuka browser untuk login ({}): {e}", flow.login))?;

    for _ in 0..MAX_POLL_ATTEMPTS {
        if cancel_flag.load(Ordering::SeqCst) {
            return Err("Proses login dibatalkan.".to_string());
        }

        tokio::time::sleep(Duration::from_secs(POLL_INTERVAL_SECS)).await;

        if cancel_flag.load(Ordering::SeqCst) {
            return Err("Proses login dibatalkan.".to_string());
        }

        let poll_res = client
            .post(&flow.poll.endpoint)
            .form(&[("token", flow.poll.token.as_str())])
            .send()
            .await;

        let Ok(res) = poll_res else {
            continue;
        };

        if res.status().is_success() {
            let creds: LoginCredentials = res
                .json()
                .await
                .map_err(|e| format!("Data kredensial login tidak valid: {e}"))?;
            return Ok(creds);
        }
    }

    Err("Waktu login habis (5 menit). Silakan coba login kembali.".to_string())
}
