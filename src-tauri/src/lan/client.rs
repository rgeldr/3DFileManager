use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::header::{AUTHORIZATION, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::addr::{self, AdapterKind};
use super::pairing::PairPoll;
use crate::db::{Bootstrap, FileRow, PrintEventRow, PrintQueueBoard};
use crate::import::ImportSummary;

#[derive(Clone)]
pub struct LanHttpClient {
    host: String,
    port: u16,
    token: String,
    client: Client,
}

impl LanHttpClient {
    pub fn validate_connect_target_on_adapter(host: &str, local_kind: AdapterKind) -> Result<(), String> {
        validate_connect_target_on_adapter(host, local_kind)
    }

    pub fn new(host: String, port: u16, token: String) -> Result<Self, String> {
        validate_connect_target(&host)?;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            host,
            port,
            token,
            client,
        })
    }

    fn base(&self) -> String {
        format!("http://{}:{}", self.host, self.port)
    }

    fn bearer(&self) -> Result<HeaderValue, String> {
        HeaderValue::from_str(&format!("Bearer {}", self.token)).map_err(|e| e.to_string())
    }

    pub fn request_pair(host: &str, port: u16, client_name: &str) -> Result<String, String> {
        validate_connect_target(host)?;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        let url = format!("http://{host}:{port}/v1/pair");
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            client_name: &'a str,
        }
        let response = client
            .post(url)
            .json(&Body { client_name })
            .send()
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(response.text().unwrap_or_else(|_| "Pair failed.".into()));
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct PairResponse {
            request_id: String,
        }
        let body: PairResponse = response.json().map_err(|e| e.to_string())?;
        Ok(body.request_id)
    }

    pub fn poll_pair(host: &str, port: u16, request_id: &str) -> Result<PairPoll, String> {
        validate_connect_target(host)?;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        let url = format!("http://{host}:{port}/v1/pair/{request_id}");
        let response = client.get(url).send().map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(response.text().unwrap_or_else(|_| "Pair poll failed.".into()));
        }
        response.json().map_err(|e| e.to_string())
    }

    pub fn bootstrap(&self) -> Result<Bootstrap, String> {
        self.get_json("/v1/bootstrap")
    }

    pub fn get_file(&self, id: i64) -> Result<FileRow, String> {
        self.get_json(&format!("/v1/files/{id}"))
    }

    pub fn list_files_json(&self, query: &str) -> Result<Vec<FileRow>, String> {
        let value: Value = self.get_json(&format!("/v1/files?{query}"))?;
        let files = value
            .get("files")
            .cloned()
            .ok_or_else(|| "Missing files.".to_string())?;
        serde_json::from_value(files).map_err(|e| e.to_string())
    }

    pub fn get_print_queue(&self) -> Result<PrintQueueBoard, String> {
        self.get_json("/v1/print-queue")
    }

    pub fn set_tags(&self, id: i64, tags: &[String]) -> Result<(), String> {
        self.put_json(&format!("/v1/files/{id}/tags"), &serde_json::json!({ "tags": tags }))
    }

    pub fn patch_meta(&self, id: i64, creator: Option<&str>, notes: Option<&str>) -> Result<(), String> {
        self.patch_json(
            &format!("/v1/files/{id}/meta"),
            &serde_json::json!({ "creator": creator, "notes": notes }),
        )
    }

    pub fn set_print_status(&self, id: i64, status: &str) -> Result<(), String> {
        self.put_json(
            &format!("/v1/files/{id}/print-status"),
            &serde_json::json!({ "status": status }),
        )
    }

    pub fn apply_bulk_meta(&self, ids: &[i64], creator: Option<&str>, tags: Option<&[String]>) -> Result<(), String> {
        self.post_json(
            "/v1/meta/bulk",
            &serde_json::json!({ "fileIds": ids, "creator": creator, "tags": tags }),
        )
    }

    pub fn log_print_event(
        &self,
        id: i64,
        printed_at: i64,
        outcome: &str,
        quantity: i64,
        notes: &str,
        material: &str,
        printer: &str,
        duration_secs: Option<i64>,
    ) -> Result<i64, String> {
        let value: Value = self.post_json_value(
            &format!("/v1/files/{id}/print-events"),
            &serde_json::json!({
                "printedAt": printed_at,
                "outcome": outcome,
                "quantity": quantity,
                "notes": notes,
                "material": material,
                "printer": printer,
                "durationSecs": duration_secs,
            }),
        )?;
        value
            .get("eventId")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| "Missing eventId.".to_string())
    }

    pub fn list_print_events(&self, id: i64) -> Result<Vec<PrintEventRow>, String> {
        let value: Value = self.get_json(&format!("/v1/files/{id}/print-events"))?;
        let rows = value.get("events").cloned().ok_or_else(|| "Missing events.".to_string())?;
        serde_json::from_value(rows).map_err(|e| e.to_string())
    }

    pub fn text_preview(&self, id: i64) -> Result<String, String> {
        let value: Value = self.get_json(&format!("/v1/files/{id}/text-preview"))?;
        Ok(value
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string())
    }

    pub fn fetch_content(&self, id: i64, dest: &std::path::Path) -> Result<(), String> {
        let url = format!("{}{}", self.base(), format!("/v1/files/{id}/content"));
        let mut response = self
            .client
            .get(url)
            .header(AUTHORIZATION, self.bearer()?)
            .send()
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(response.text().unwrap_or_else(|_| "Download failed.".into()));
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
        std::io::copy(&mut response, &mut file).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn fetch_thumb(&self, sha: &str, dest: &std::path::Path) -> Result<(), String> {
        let url = format!("{}{}", self.base(), format!("/v1/thumbs/{sha}"));
        let mut response = self
            .client
            .get(url)
            .header(AUTHORIZATION, self.bearer()?)
            .send()
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err("Thumb download failed.".into());
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
        std::io::copy(&mut response, &mut file).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn start_import(
        &self,
        folder_id: Option<i64>,
        files: Vec<super::batches::DeclaredUploadFile>,
    ) -> Result<String, String> {
        let value: Value = self.post_json_value(
            "/v1/imports",
            &serde_json::json!({ "folderId": folder_id, "files": files }),
        )?;
        value
            .get("batchId")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| "Missing batchId.".to_string())
    }

    pub fn finish_import(&self, batch_id: &str) -> Result<ImportSummary, String> {
        let value = self.post_json_value_timeout(
            &format!("/v1/imports/{batch_id}/finish"),
            &serde_json::json!({}),
            Duration::from_secs(6 * 60 * 60),
        )?;
        serde_json::from_value(value).map_err(|e| e.to_string())
    }

    pub fn cancel_import(&self, batch_id: &str) -> Result<(), String> {
        let url = format!("{}/v1/imports/{batch_id}", self.base());
        let response = self
            .client
            .delete(url)
            .header(AUTHORIZATION, self.bearer()?)
            .send()
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(response.text().unwrap_or_else(|_| "Cancel failed.".into()));
        }
        Ok(())
    }

    pub fn list_tags(&self) -> Result<Vec<String>, String> {
        let value: Value = self.get_json("/v1/tags")?;
        let tags = value.get("tags").cloned().ok_or_else(|| "Missing tags.".to_string())?;
        serde_json::from_value(tags).map_err(|e| e.to_string())
    }

    pub fn list_tag_counts(&self, query: &str) -> Result<Vec<crate::db::TagCount>, String> {
        let value: Value = self.get_json(&format!("/v1/tag-counts?{query}"))?;
        let tags = value.get("tags").cloned().ok_or_else(|| "Missing tags.".to_string())?;
        serde_json::from_value(tags).map_err(|e| e.to_string())
    }

    pub fn list_type_counts(&self, query: &str) -> Result<Vec<crate::db::TypeCount>, String> {
        let value: Value = self.get_json(&format!("/v1/type-counts?{query}"))?;
        let types = value.get("types").cloned().ok_or_else(|| "Missing types.".to_string())?;
        serde_json::from_value(types).map_err(|e| e.to_string())
    }

    pub fn list_creators(&self, query: &str) -> Result<Vec<String>, String> {
        let value: Value = self.get_json(&format!("/v1/creators?{query}"))?;
        let creators = value
            .get("creators")
            .cloned()
            .ok_or_else(|| "Missing creators.".to_string())?;
        serde_json::from_value(creators).map_err(|e| e.to_string())
    }

    pub fn add_tags_to_files(&self, ids: &[i64], tags: &[String]) -> Result<i64, String> {
        let value = self.post_json_value(
            "/v1/tags/add",
            &serde_json::json!({ "fileIds": ids, "tags": tags }),
        )?;
        Ok(value.get("count").and_then(|v| v.as_i64()).unwrap_or(ids.len() as i64))
    }

    pub fn add_tags_under_folder(&self, folder_id: Option<i64>, tags: &[String]) -> Result<i64, String> {
        let id = folder_id.unwrap_or(0);
        let value = self.post_json_value(
            &format!("/v1/folders/{id}/tags"),
            &serde_json::json!({ "tags": tags }),
        )?;
        Ok(value.get("count").and_then(|v| v.as_i64()).unwrap_or(0))
    }

    pub fn set_creator_under_folder(
        &self,
        folder_id: Option<i64>,
        creator: &str,
        include_subfolders: bool,
    ) -> Result<i64, String> {
        let id = folder_id.unwrap_or(0);
        let value = self.post_json_value(
            &format!("/v1/folders/{id}/creator"),
            &serde_json::json!({ "creator": creator, "includeSubfolders": include_subfolders }),
        )?;
        Ok(value.get("count").and_then(|v| v.as_i64()).unwrap_or(0))
    }

    pub fn count_files_for_scope(&self, folder_id: Option<i64>, include_subfolders: bool) -> Result<i64, String> {
        let value: Value = self.get_json(&format!(
            "/v1/count-scope?folderId={}&includeSubfolders={include_subfolders}",
            folder_id.unwrap_or(0)
        ))?;
        value
            .get("count")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| "Missing count.".to_string())
    }

    pub fn library_stats(&self) -> Result<crate::db::LibraryStats, String> {
        self.get_json("/v1/stats")
    }

    pub fn missing_files(&self) -> Result<Vec<FileRow>, String> {
        let value: Value = self.get_json("/v1/missing")?;
        let files = value.get("files").cloned().ok_or_else(|| "Missing files.".to_string())?;
        serde_json::from_value(files).map_err(|e| e.to_string())
    }

    pub fn list_tag_colors(&self) -> Result<Vec<crate::db::TagColorRow>, String> {
        let value: Value = self.get_json("/v1/tag-colors")?;
        let rows = value.get("tags").cloned().ok_or_else(|| "Missing tags.".to_string())?;
        serde_json::from_value(rows).map_err(|e| e.to_string())
    }

    pub fn put_import_file_from_path(
        &self,
        batch_id: &str,
        relative_path: &str,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let url = format!(
            "{}/v1/imports/{batch_id}/files/{}",
            self.base(),
            encode_upload_relpath(relative_path)
        );
        let response = self
            .client
            .put(url)
            .timeout(Duration::from_secs(6 * 60 * 60))
            .header(AUTHORIZATION, self.bearer()?)
            .body(file)
            .send()
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(response.text().unwrap_or_else(|_| "Upload failed.".into()));
        }
        Ok(())
    }

    fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T, String> {
        let value = self.get_json_value(path)?;
        serde_json::from_value(value).map_err(|e| e.to_string())
    }

    fn get_json_value(&self, path: &str) -> Result<Value, String> {
        let url = format!("{}{path}", self.base());
        let response = self
            .client
            .get(url)
            .header(AUTHORIZATION, self.bearer()?)
            .send()
            .map_err(|e| e.to_string())?;
        if response.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err("Unauthorized.".into());
        }
        if !response.status().is_success() {
            return Err(response.text().unwrap_or_else(|_| "Request failed.".into()));
        }
        response.json().map_err(|e| e.to_string())
    }

    fn put_json(&self, path: &str, body: &Value) -> Result<(), String> {
        let url = format!("{}{path}", self.base());
        let response = self
            .client
            .put(url)
            .header(AUTHORIZATION, self.bearer()?)
            .json(body)
            .send()
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(response.text().unwrap_or_else(|_| "Request failed.".into()));
        }
        Ok(())
    }

    fn patch_json(&self, path: &str, body: &Value) -> Result<(), String> {
        let url = format!("{}{path}", self.base());
        let response = self
            .client
            .patch(url)
            .header(AUTHORIZATION, self.bearer()?)
            .json(body)
            .send()
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(response.text().unwrap_or_else(|_| "Request failed.".into()));
        }
        Ok(())
    }

    fn post_json(&self, path: &str, body: &Value) -> Result<(), String> {
        self.post_json_value(path, body)?;
        Ok(())
    }

    fn post_json_value(&self, path: &str, body: &Value) -> Result<Value, String> {
        self.post_json_value_timeout(path, body, Duration::from_secs(120))
    }

    fn post_json_value_timeout(
        &self,
        path: &str,
        body: &Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let url = format!("{}{path}", self.base());
        let response = self
            .client
            .post(url)
            .timeout(timeout)
            .header(AUTHORIZATION, self.bearer()?)
            .json(body)
            .send()
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(response.text().unwrap_or_else(|_| "Request failed.".into()));
        }
        response.json().map_err(|e| e.to_string())
    }
}

fn encode_upload_relpath(relative_path: &str) -> String {
    relative_path
        .replace('\\', "/")
        .split('/')
        .map(encode_component)
        .collect::<Vec<_>>()
        .join("/")
}

fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn validate_connect_target_on_adapter(host: &str, local_kind: AdapterKind) -> Result<(), String> {
    let ip = addr::parse_ipv4_only(host)?;
    if !addr::address_allowed_on_adapter(ip, local_kind, false) {
        return Err("Only private-network host addresses are allowed.".into());
    }
    Ok(())
}

pub fn validate_connect_target(host: &str) -> Result<(), String> {
    let ip = addr::parse_ipv4_only(host)?;
    match addr::classify_ipv4(ip) {
        addr::AddressPolicy::Rejected => {
            Err("Only private-network host addresses are allowed.".into())
        }
        addr::AddressPolicy::AllowedPrivate => Ok(()),
        addr::AddressPolicy::AllowedCgnatVpnOnly => {
            validate_connect_target_on_adapter(host, super::adapters::route_adapter_kind(ip))
        }
    }
}