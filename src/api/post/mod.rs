pub(crate) mod new_client;
use new_client::new_client_handler;
pub(crate) mod new_credit_and_debit_transaction;
use new_credit_and_debit_transaction::{TransactionType, new_transaction_handler};
pub(crate) mod store_balances;
use store_balances::store_balances_handler;

use actix_web::{HttpResponse, web};
use serde_json::{Value, json};

use crate::AppState;

pub async fn post_methods() -> HttpResponse {
    HttpResponse::Ok().json(json!({
        "API_VERSION": crate::api::API_VERSION,
        "methods": ["check", "new_client", "new_credit_transaction", "new_debit_transaction", "store_balances"]
    }))
}

pub async fn post_dispatch(
    path: web::Path<String>,
    payload: Option<web::Json<Value>>,
    state: web::Data<AppState>,
) -> HttpResponse {
    match path.as_str() {
        "check" => HttpResponse::Ok().body("POST OK"),
        "new_client" => {
            let body = match payload {
                Some(v) => v.into_inner(),
                None => return HttpResponse::BadRequest().body("missing JSON payload"),
            };
            new_client_handler(body, state).await
        }
        "new_credit_transaction" => {
            let body = match payload {
                Some(v) => v.into_inner(),
                None => return HttpResponse::BadRequest().body("missing JSON payload"),
            };
            new_transaction_handler(body, state, TransactionType::Credit).await
        }
        "new_debit_transaction" => {
            let body = match payload {
                Some(v) => v.into_inner(),
                None => return HttpResponse::BadRequest().body("missing JSON payload"),
            };
            new_transaction_handler(body, state, TransactionType::Debit).await
        }
        // Even if there is no payload, we want to execute the handler.
        // If the payload is not wrapped in an Option, it will only work
        // if an empty JSON object is sent, which is not what we want.
        // I found this out when testing with Requestly.
        "store_balances" => store_balances_handler(state).await,

        _ => HttpResponse::NotFound().body("unknown method"),
    }
}
