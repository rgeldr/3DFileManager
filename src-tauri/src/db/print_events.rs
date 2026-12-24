const STATUSES: &[&str] = &["unprinted", "want", "queued", "printing", "printed", "failed"];

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintQueueCard {
    pub id: i64,
    pub sort_name: String,
    pub print_status: String,
    pub print_count: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintQueueBoard {
    pub want: Vec<PrintQueueCard>,
    pub queued: Vec<PrintQueueCard>,
    pub printing: Vec<PrintQueueCard>,
    pub printed: Vec<PrintQueueCard>,
    pub failed: Vec<PrintQueueCard>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintEventRow {
    pub id: i64,
    pub file_id: i64,
    pub printed_at: i64,
    pub outcome: String,
    pub quantity: i64,
    pub notes: String,
    pub material: String,
    pub printer: String,
    pub duration_secs: Option<i64>,
    pub created_at: i64,
}

pub fn normalize_print_status(raw: &str) -> Result<String, String> {
    let value = raw.trim().to_ascii_lowercase();
    if STATUSES.contains(&value.as_str()) {
        Ok(value)
    } else {
        Err(format!("Unknown print status: {raw}"))
    }
}

fn normalize_outcome(raw: &str) -> Result<&'static str, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "printed" => Ok("printed"),
        "failed" => Ok("failed"),
        "cancelled" => Ok("cancelled"),
        _ => Err(format!("Unknown print outcome: {raw}")),
    }
}

fn status_after_outcome(current_status: &str, outcome: &str) -> Result<String, String> {
    match outcome {
        "printed" => Ok("printed".into()),
        "failed" => Ok("failed".into()),
        "cancelled" if current_status == "printing" => Ok("queued".into()),
        "cancelled" => Ok(current_status.into()),
        _ => Err("Invalid outcome".into()),
    }
}

impl super::AppDb {
    pub fn set_print_status(&self, file_id: i64, status: &str) -> Result<(), String> {
        let status = normalize_print_status(status)?;
        let exists: bool = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM files WHERE id = ?1 AND missing = 0",
                [file_id],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n > 0)
            .unwrap_or(false);
        if !exists {
            return Err(format!("No file with id {file_id}."));
        }
        self.conn
            .execute(
                "UPDATE files SET print_status = ?1 WHERE id = ?2",
                params![status, file_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn log_print_event(
        &self,
        file_id: i64,
        printed_at: i64,
        outcome: &str,
        quantity: i64,
        notes: &str,
        material: &str,
        printer: &str,
        duration_secs: Option<i64>,
    ) -> Result<i64, String> {
        let outcome = normalize_outcome(outcome)?;
        if quantity < 1 {
            return Err("Quantity must be at least 1.".into());
        }
        if duration_secs.is_some_and(|secs| secs < 0) {
            return Err("Duration must be zero or greater.".into());
        }
        let tx = self.conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let current: String = tx
            .query_row(
                "SELECT print_status FROM files WHERE id = ?1 AND missing = 0",
                [file_id],
                |r| r.get(0),
            )
            .map_err(|_| format!("No file with id {file_id}."))?;
        let created_at = print_now();
        tx.execute(
            "INSERT INTO print_events (file_id, printed_at, outcome, quantity, notes, material, printer, duration_secs, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                file_id,
                printed_at,
                outcome,
                quantity,
                notes,
                material,
                printer,
                duration_secs,
                created_at
            ],
        )
        .map_err(|e| e.to_string())?;
        let event_id = tx.last_insert_rowid();
        let next = status_after_outcome(&current, outcome)?;
        tx.execute(
            "UPDATE files SET print_status = ?1 WHERE id = ?2",
            params![next, file_id],
        )
        .map_err(|e| e.to_string())?;
        refresh_print_derived_fields(&tx, file_id)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(event_id)
    }

    pub fn get_print_queue_board(&self) -> Result<PrintQueueBoard, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, sort_name, print_status, print_count FROM files
                 WHERE missing = 0 AND print_status IN ('want', 'queued', 'printing', 'printed', 'failed')
                 ORDER BY sort_name COLLATE NOCASE, id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(PrintQueueCard {
                    id: r.get(0)?,
                    sort_name: r.get(1)?,
                    print_status: r.get(2)?,
                    print_count: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let mut board = PrintQueueBoard {
            want: Vec::new(),
            queued: Vec::new(),
            printing: Vec::new(),
            printed: Vec::new(),
            failed: Vec::new(),
        };
        for card in rows {
            match card.print_status.as_str() {
                "want" => board.want.push(card),
                "queued" => board.queued.push(card),
                "printing" => board.printing.push(card),
                "printed" => board.printed.push(card),
                "failed" => board.failed.push(card),
                _ => {}
            }
        }
        Ok(board)
    }

    pub fn list_print_events(&self, file_id: i64) -> Result<Vec<PrintEventRow>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, file_id, printed_at, outcome, quantity, notes, material, printer, duration_secs, created_at
                 FROM print_events WHERE file_id = ?1 ORDER BY printed_at DESC, id DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([file_id], |r| {
                Ok(PrintEventRow {
                    id: r.get(0)?,
                    file_id: r.get(1)?,
                    printed_at: r.get(2)?,
                    outcome: r.get(3)?,
                    quantity: r.get(4)?,
                    notes: r.get(5)?,
                    material: r.get(6)?,
                    printer: r.get(7)?,
                    duration_secs: r.get(8)?,
                    created_at: r.get(9)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(rows)
    }

    pub fn delete_print_event(&self, event_id: i64) -> Result<(), String> {
        let tx = self.conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let file_id: Option<i64> = tx
            .query_row(
                "SELECT file_id FROM print_events WHERE id = ?1",
                [event_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some(file_id) = file_id else {
            return Err("Print event not found.".into());
        };
        tx.execute("DELETE FROM print_events WHERE id = ?1", [event_id])
            .map_err(|e| e.to_string())?;
        refresh_print_derived_fields(&tx, file_id)?;
        let status: String = tx
            .query_row("SELECT print_status FROM files WHERE id = ?1", [file_id], |r| {
                r.get(0)
            })
            .map_err(|e| e.to_string())?;
        let count: i64 = tx
            .query_row(
                "SELECT COALESCE(SUM(quantity), 0) FROM print_events WHERE file_id = ?1 AND outcome = 'printed'",
                [file_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if count == 0 && status == "printed" {
            tx.execute(
                "UPDATE files SET print_status = 'unprinted' WHERE id = ?1",
                [file_id],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub fn refresh_print_derived_fields(conn: &Connection, file_id: i64) -> Result<(), String> {
    let (count, last): (i64, Option<i64>) = conn
        .query_row(
            "SELECT COALESCE(SUM(quantity), 0), MAX(printed_at) FROM print_events WHERE file_id = ?1 AND outcome = 'printed'",
            [file_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE files SET print_count = ?1, last_printed_at = ?2 WHERE id = ?3",
        params![count, last, file_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn print_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
