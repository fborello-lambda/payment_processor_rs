use crate::{AppState, User};
use actix_web::{HttpResponse, web};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ClientData {
    pub client_name: String,
    pub birth_date: NaiveDate,
    pub document_number: String,
    pub country: String,
}

type NewClientPayload = ClientData;

// Could be taken from a config file.
const ALLOWED_AGE: i64 = 18;
const ALLOWED_COUNTRIES: [&str; 5] = ["Argentina", "Brazil", "Chile", "Uruguay", "Peru"];

// I was missing the ^. And with LazyLock the program doesn't recompile the regex.
// Using as reference: DNI Argentino 8digits
// https://regex101.com/r/cbFHbt/1
// This unwrap is not ideal, but it should crash at the start of the program.
static DNI_PATTERN: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"^\d{8}$").unwrap());

pub async fn new_client_handler(payload: Value, _state: web::Data<AppState>) -> HttpResponse {
    let req: NewClientPayload = match serde_json::from_value(payload) {
        Ok(v) => v,
        Err(e) => {
            return HttpResponse::BadRequest().body(format!("invalid payload for new_client: {e}"));
        }
    };

    // There should be some validations.
    // I will implement some, but in a real application, I would use something more robust.
    // A "validator" crate and even the same DB engine could be used to enforce some of these rules.

    // 1. Client name should not be empty, and should be less than X characters
    if req.client_name.trim().is_empty() || req.client_name.len() > 100 {
        return HttpResponse::BadRequest()
            .body("client_name should be non-empty and less than 100 characters");
    }
    // 2. Birth date should be a valid date, and the client could have a minimum age (e.g., 18 years old)
    let today = chrono::Utc::now().date_naive();
    if req.birth_date > today {
        return HttpResponse::BadRequest().body("birth_date cannot be in the future");
    }

    // https://docs.rs/chrono/latest/chrono/struct.DateTime.html#method.checked_sub_months
    let allowed_age_years_ago = today
        .checked_sub_months(chrono::Months::new((ALLOWED_AGE * 12) as u32))
        .unwrap_or(today);

    if req.birth_date > allowed_age_years_ago {
        return HttpResponse::BadRequest()
            .body(format!("client must be at least {} years old", ALLOWED_AGE));
    }
    // 3. Document number should be valid (e.g., match a regex pattern)
    if !DNI_PATTERN.is_match(&req.document_number) {
        return HttpResponse::BadRequest().body("document_number is invalid, must be 8 digits");
    }

    // 4. Country should be a valid country
    if !ALLOWED_COUNTRIES.contains(&req.country.as_str()) {
        return HttpResponse::BadRequest().body(format!(
            "country must be one of the following: {:?}",
            ALLOWED_COUNTRIES
        ));
    }

    /* Handle these in the DB engine (if there is one present):

    1. El número de documento no se puede repetir en la base de clientes.
    2. El servicio debe devolver como respuesta, el ID del cliente creado (se debe
    generar internamente y ser único).

    1. Autoincrement ID.
    2. Check `document_number` before Creating user.
    */

    {
        // This is blocking but it doesn't deadlock because it's not held across an .await
        // https://tokio.rs/tokio/tutorial/shared-state#on-using-stdsyncmutex
        let mut db = match _state.db.lock() {
            Ok(guard) => guard,
            Err(e) => {
                return HttpResponse::InternalServerError().body(format!(
                    "Internal Server Error - failed to acquire db lock: {e}"
                ));
            }
        };

        // Check if document_number already exists
        let duplicate = db
            .values()
            .any(|u| u.client_data.document_number == req.document_number);
        if duplicate {
            return HttpResponse::BadRequest().body(format!(
                "User with document_number: {} already exists",
                req.document_number
            ));
        }

        // No race condition here: the duplicate check and insert are both
        // inside the same Mutex lock scope, so no other thread can interleave.
        // Note: fetch_add may "waste" an ID if a later check fails, but that's harmless.
        // Autoincrement ID
        let id = _state
            .current_user_counter
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;

        db.insert(
            id,
            User {
                client_data: req.clone(),
                balance: Decimal::ZERO,
            },
        );

        HttpResponse::Ok().json(serde_json::json!({
            "client_id": id,
            "message": format!("New client '{}' created successfully!", req.client_name)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppState;
    use actix_web::{body::to_bytes, http::StatusCode, web};
    use serde_json::json;
    use std::{
        collections::HashMap,
        sync::{Mutex, atomic::AtomicU64},
    };

    fn test_state() -> web::Data<AppState> {
        web::Data::new(AppState {
            db: Mutex::new(HashMap::new()),
            current_user_counter: AtomicU64::new(0),
            current_files_counter: AtomicU64::new(0),
        })
    }

    #[actix_web::test]
    async fn test_new_client_handler_ok() {
        let state = test_state();

        let payload = json!({
            "client_name": "testing",
            "birth_date": "2001-01-01",
            "document_number": "12345678",
            "country": "Argentina"
        });

        let resp = new_client_handler(payload, state).await;
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[actix_web::test]
    async fn test_new_client_handler_bad_payload() {
        let state = test_state();

        let payload = json!({
            "client_name": "testing",
            "birth_date": "01/01/2001",
            "document_number": "12345678",
            "country": "Argentina"
        });

        let resp = new_client_handler(payload, state).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[actix_web::test]
    async fn test_new_client_handler_missing_field() {
        let state = test_state();

        let payload = json!({
                "client_name": "testing",
                "birth_date": "2001-01-01",
                "document_number": "12345678"
                // "country" is missing});
        });

        let resp = new_client_handler(payload, state).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");

        assert!(body.contains("missing field `country`"));
    }

    #[actix_web::test]
    async fn test_new_client_handler_check_client_name() {
        let state = test_state();

        let payload = json!({
                "client_name": "",
                "birth_date": "2001-01-01",
                "document_number": "12345678",
                "country": "Argentina"
        });

        let resp = new_client_handler(payload, state).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");

        assert!(body.contains("client_name should be non-empty and less than 100 characters"));
    }

    #[actix_web::test]
    async fn test_new_client_handler_check_country() {
        let state = test_state();

        let payload = json!({
                "client_name": "testing",
                "birth_date": "2001-01-01",
                "document_number": "12345678",
                "country": "España"
        });

        let resp = new_client_handler(payload, state).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");

        assert!(body.contains("country must be one of the following:"));
    }

    #[actix_web::test]
    async fn test_new_client_handler_check_future_birth_date() {
        let state = test_state();

        let payload = json!({
                "client_name": "testing",
                "birth_date": "2027-01-01",
                "document_number": "12345678",
                "country": "Argentina"
        });

        let resp = new_client_handler(payload, state).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");

        assert!(body.contains("birth_date cannot be in the future"));
    }

    #[actix_web::test]
    async fn test_new_client_handler_check_allowed_age() {
        let state = test_state();

        let payload = json!({
                "client_name": "testing",
                "birth_date": "2010-01-01",
                "document_number": "12345678",
                "country": "Argentina"
        });

        let resp = new_client_handler(payload, state).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");

        assert!(body.contains("client must be at least"));
    }

    #[actix_web::test]
    async fn test_new_client_handler_check_dni() {
        let state = test_state();

        let payload = json!({
                "client_name": "testing",
                "birth_date": "2001-01-01",
                "document_number": "1234567",
                "country": "Argentina"
        });

        let resp = new_client_handler(payload, state).await;
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");

        assert!(body.contains("document_number is invalid, must be 8 digits"));
    }

    #[actix_web::test]
    async fn test_new_client_same_dni() {
        let state = test_state();

        let payload = json!({
                "client_name": "testing",
                "birth_date": "2001-01-01",
                "document_number": "12345678",
                "country": "Argentina"
        });

        let resp1 = new_client_handler(payload.clone(), state.clone()).await;
        assert_eq!(resp1.status(), StatusCode::OK);
        let resp2 = new_client_handler(payload, state).await;
        assert_eq!(resp2.status(), StatusCode::BAD_REQUEST);
        let body_bytes = to_bytes(resp2.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");

        assert!(body.contains("already exists"));
    }

    #[actix_web::test]
    async fn test_new_client_triple() {
        let state = test_state();

        let payload = json!({
                "client_name": "testing",
                "birth_date": "2001-01-01",
                "document_number": "12345678",
                "country": "Argentina"
        });

        let resp1 = new_client_handler(payload.clone(), state.clone()).await;
        assert_eq!(resp1.status(), StatusCode::OK);
        let body1_bytes = to_bytes(resp1.into_body()).await.expect("read body");
        let body1: serde_json::Value = serde_json::from_slice(&body1_bytes).expect("json body");
        assert_eq!(body1.get("client_id").and_then(|v| v.as_u64()), Some(1));

        let mut payload2 = payload.clone();
        payload2["document_number"] = json!("12345679");

        let resp2 = new_client_handler(payload2, state.clone()).await;
        assert_eq!(resp2.status(), StatusCode::OK);
        let body2_bytes = to_bytes(resp2.into_body()).await.expect("read body");
        let body2: serde_json::Value = serde_json::from_slice(&body2_bytes).expect("json body");
        assert_eq!(body2.get("client_id").and_then(|v| v.as_u64()), Some(2));

        let mut payload3 = payload.clone();
        payload3["document_number"] = json!("12345680");

        let resp3 = new_client_handler(payload3, state.clone()).await;
        assert_eq!(resp3.status(), StatusCode::OK);
        let body3_bytes = to_bytes(resp3.into_body()).await.expect("read body");
        let body3: serde_json::Value = serde_json::from_slice(&body3_bytes).expect("json body");
        assert_eq!(body3.get("client_id").and_then(|v| v.as_u64()), Some(3));
    }
}
