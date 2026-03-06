use crate::AppState;
use actix_web::{HttpResponse, web};

pub async fn client_balance_handler(state: web::Data<AppState>, id: String) -> HttpResponse {
    // First parse the id to u64
    let client_id: u64 = match id.parse() {
        Ok(v) => v,
        Err(e) => {
            return HttpResponse::BadRequest()
                .body(format!("invalid client_id for client_balance: {e}"));
        }
    };

    // Get the client balance from the state.
    let balance;
    {
        // This is blocking but it doesn't deadlock because it's not held across an .await
        // https://tokio.rs/tokio/tutorial/shared-state#on-using-stdsyncmutex
        let db = match state.db.lock() {
            Ok(guard) => guard,
            Err(e) => {
                return HttpResponse::InternalServerError().body(format!(
                    "Internal Server Error - failed to acquire db lock: {e}"
                ));
            }
        };

        let client = match db.get(&client_id) {
            Some(c) => c,
            None => {
                return HttpResponse::NotFound()
                    .body(format!("Client with ID {} not found", client_id));
            }
        };

        balance = client.balance;
    }

    HttpResponse::Ok().json(serde_json::json!({
        "client_id": client_id,
        "balance": balance
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppState;
    use actix_web::{body::to_bytes, http::StatusCode, web};
    use chrono::NaiveDate;
    use rust_decimal::Decimal;
    use std::str::FromStr;
    use std::{
        collections::HashMap,
        sync::{Mutex, atomic::AtomicU64},
    };

    fn test_state() -> web::Data<AppState> {
        let user = crate::User {
            client_data: crate::ClientData {
                client_name: "test".to_string(),
                birth_date: NaiveDate::from_ymd_opt(2001, 1, 1).unwrap(),
                document_number: "12345678".to_string(),
                country: "Argentina".to_string(),
            },
            balance: Decimal::new(200, 0), // 200.0
        };
        let db = Mutex::new({
            let mut m = HashMap::new();
            m.insert(1, user);
            m
        });
        web::Data::new(AppState {
            db,
            current_user_counter: AtomicU64::new(1),
            current_files_counter: AtomicU64::new(0),
        })
    }

    #[actix_web::test]
    async fn test_client_balance_handler_ok() {
        let state = test_state();
        let client_id = "1".to_string();
        let resp = client_balance_handler(state, client_id).await;
        assert_eq!(resp.status(), StatusCode::OK);

        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");
        let json_body: serde_json::Value =
            serde_json::from_str::<serde_json::Value>(&body).expect("valid JSON");
        let balance: Decimal =
            Decimal::from_str(json_body["balance"].as_str().expect("balance as str")).unwrap();

        assert_eq!(json_body["client_id"], 1);
        assert_eq!(balance, Decimal::new(200, 0));
    }

    #[actix_web::test]
    async fn test_client_balance_handler_cant_parse() {
        let state = test_state();
        let client_id = "not_a_u64".to_string();
        let resp = client_balance_handler(state, client_id).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");

        assert!(body.contains("invalid client_id for client_balance"));
    }
}
