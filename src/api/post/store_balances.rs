use crate::AppState;
use actix_web::{HttpResponse, web};
use rust_decimal::Decimal;
use std::io::Write;
use std::path::{Path, PathBuf};

pub async fn store_balances_handler(state: web::Data<AppState>) -> HttpResponse {
    let out_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    store_balances_at(state, &out_dir).await
}
async fn store_balances_at(state: web::Data<AppState>, out_dir: &Path) -> HttpResponse {
    /* Constraints:
    Debe persistir en archivo todos los IDs de clientes y sus balances. Este
    servicio debe limpiar los balances de los clientes (sólo su balance), de forma
    que todos los clientes queden con balance 0 en memoria, pero sus balances
    previos almacenados en el archivo.
    El formato del nombre del archivo deberá ser “DDMMYYYY_FILE
    COUNTER.DAT”, por ejemplo: “01122023_10.DAT” donde “01122023”
    corresponde a la fecha (01/12/2023) y el “10” identifica a que es el archivo n° 10
    generado (desde el inicio del servicio).
    */

    /*
    format:
    ID_CLIENTE<espacio>BALANCE<Salto de línea>
     */

    let now = chrono::Local::now();
    //https://docs.rs/chrono/latest/chrono/format/strftime/index.html
    let date_str = now.format("%d%m%Y").to_string();
    let counter = state
        .current_files_counter
        .load(std::sync::atomic::Ordering::Relaxed);
    let file_name = format!("{}_{}.DAT", date_str, counter);
    let file_path = out_dir.join(&file_name);

    let mut file = match std::fs::File::create(&file_path) {
        Ok(f) => f,
        Err(e) => {
            return HttpResponse::InternalServerError().body(format!("Failed to create file: {e}"));
        }
    };

    {
        // This is blocking but it doesn't deadlock because it's not held across an .await
        // https://tokio.rs/tokio/tutorial/shared-state#on-using-stdsyncmutex
        let mut db = match state.db.lock() {
            Ok(guard) => guard,
            Err(e) => {
                return HttpResponse::InternalServerError().body(format!(
                    "Internal Server Error - failed to acquire db lock: {e}"
                ));
            }
        };

        // It can be sorted by client_id or by balance.
        // Leaving as is.
        for (client_id, client) in db.iter_mut() {
            if let Err(e) = writeln!(file, "{} {}", client_id, client.balance) {
                return HttpResponse::InternalServerError().body(format!(
                    "Internal Server Error - failed to write to file: {e}"
                ));
            }
            // If an error occurs while writing, we return early and the balances won't be cleared in memory,
            // which is fine because the file won't be complete/correct,
            // so we shouldn't clear the balances in memory either.
            // There should be a termination line indicating the file is complete.

            // Clear balance in memory
            client.balance = Decimal::ZERO;
        }

        if let Err(e) = write!(file, "SUCCESS") {
            return HttpResponse::InternalServerError().body(format!(
                "Internal Server Error - failed to write to file: {e}"
            ));
        }

        // Increment file counter
        state
            .current_files_counter
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    HttpResponse::Ok().body(format!("Balances have been saved at: {}", file_name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppState;
    use actix_web::{http::StatusCode, web};
    use chrono::NaiveDate;
    use std::{
        collections::HashMap,
        sync::{Mutex, atomic::AtomicU64},
    };

    fn test_state() -> web::Data<AppState> {
        let user1 = crate::User {
            client_data: crate::ClientData {
                client_name: "test".to_string(),
                birth_date: NaiveDate::from_ymd_opt(2001, 1, 1).unwrap(),
                document_number: "12345678".to_string(),
                country: "Argentina".to_string(),
            },
            balance: Decimal::new(100, 0), // 100.0
        };
        let user2 = crate::User {
            client_data: crate::ClientData {
                client_name: "test2".to_string(),
                birth_date: NaiveDate::from_ymd_opt(2001, 1, 1).unwrap(),
                document_number: "12345679".to_string(),
                country: "Argentina".to_string(),
            },
            balance: Decimal::new(100, 0), // 100.0
        };
        let db = Mutex::new({
            let mut m = HashMap::new();
            m.insert(1, user1);
            m.insert(2, user2);
            m
        });
        web::Data::new(AppState {
            db,
            current_user_counter: AtomicU64::new(2),
            current_files_counter: AtomicU64::new(0),
        })
    }

    #[actix_web::test]
    async fn test_store_balances() {
        let state = test_state();
        // https://crates.io/crates/tempfile
        let tmp = tempfile::tempdir().expect("temp dir");

        let resp = store_balances_at(state.clone(), tmp.path()).await;
        assert_eq!(resp.status(), StatusCode::OK);

        let dat_files: Vec<_> = std::fs::read_dir(tmp.path())
            .expect("read dir")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("DAT"))
            .collect();

        assert_eq!(dat_files.len(), 1);

        let content = std::fs::read_to_string(&dat_files[0]).expect("read file");
        assert!(content.contains("SUCCESS"));

        let db = state.db.lock().expect("db lock");
        assert_eq!(db.get(&1).unwrap().balance, Decimal::ZERO);
        assert_eq!(db.get(&2).unwrap().balance, Decimal::ZERO);
    }
}
