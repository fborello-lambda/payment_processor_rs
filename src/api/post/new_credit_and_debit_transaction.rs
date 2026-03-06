use crate::AppState;
use actix_web::{HttpResponse, web};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt::Display;

#[derive(Debug, Deserialize, Serialize)]
struct NewTransactionPayload {
    pub client_id: u64,
    #[serde(alias = "credit_amount", alias = "debit_amount")]
    pub amount: Decimal,
}

pub enum TransactionType {
    Credit,
    Debit,
}

impl Display for TransactionType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransactionType::Credit => write!(f, "Credit"),
            TransactionType::Debit => write!(f, "Debit"),
        }
    }
}

pub async fn new_transaction_handler(
    payload: Value,
    _state: web::Data<AppState>,
    _transaction_type: TransactionType,
) -> HttpResponse {
    let req: NewTransactionPayload = match serde_json::from_value(payload) {
        Ok(v) => v,
        Err(e) => {
            return HttpResponse::BadRequest()
                .body(format!("invalid payload for new_credit_transaction: {e}"));
        }
    };

    // Check that the amount is greater than zero.
    // Can't trust the user even if it's an internal service, we don't want to allow negative transactions.
    if req.amount <= Decimal::ZERO {
        return HttpResponse::BadRequest().body("amount must be greater than zero");
    }

    /* Constraints:
    Credit:
    Debe poder encontrar al cliente (o devolver un error adecuado)
    mediante su ID e incrementar su saldo en el monto especificado.
    El servicio debe devolver como respuesta el nuevo saldo
    del cliente. Realizar las validaciones que se crean necesarias

    Debit:
    Debe poder encontrar al cliente (o devolver un error adecuado)
    mediante su ID y decrementar su saldo en el monto especificado.
    El servicio debe devolver como respuesta el nuevo saldo
    del cliente. Realizar las validaciones que se crean necesarias.
    */

    /*
    Here we can retrieve the client by `client_id` and check if it exists
    Perform some validations, and then create a new_transaction for that client
    If the validations are correct.
    Or
    It can be done all at once with an SQL query.
    It's a tradeoff.

    1. Basically if we retrieve the client first, we can perform some validations before
    creating the transaction, but it will require two DB calls.

    2. If we perform all the logic in one SQL/Redis transaction, we can ensure atomicity and reduce the number of DB calls,
    but it might be more complex to implement and maintain.
    Also, it loads the DB with more logic, which might not be ideal for performance and scalability.

    In this case, i would go with the second option. It's the easiest to implement and it has all the necessary
    validations in place, and it ensures atomicity.

    However, in a real application, I would consider the specific requirements and constraints of the project.
    */

    let final_balance;
    let prev_balance;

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

        let client = match db.get_mut(&req.client_id) {
            Some(c) => c,
            None => {
                return HttpResponse::NotFound()
                    .body(format!("Client with ID {} not found", req.client_id));
            }
        };
        prev_balance = client.balance;
        match _transaction_type {
            TransactionType::Credit => {
                client.balance += req.amount;
                final_balance = client.balance;
            }
            TransactionType::Debit => {
                // The Challenge has no constraints regarding the balance.
                // And even the file image has a negative balance.
                // This check depends on the use case.
                // Inside the lock scope, for debit:
                if client.balance < req.amount {
                    return HttpResponse::BadRequest().body("insufficient funds");
                }

                client.balance -= req.amount;
                final_balance = client.balance;
            }
        }
    }

    HttpResponse::Ok().json(serde_json::json!({
        "client_id": req.client_id,
        "balance": final_balance,
        "prev_balance": prev_balance, 
        "message": format!("[{}] Transaction processed successfully for client {}", _transaction_type, req.client_id)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppState;
    use actix_web::{body::to_bytes, http::StatusCode, web};
    use chrono::NaiveDate;
    use serde_json::json;
    use std::collections::HashMap;
    use std::str::FromStr;
    use std::sync::{Mutex, atomic::AtomicU64};

    fn test_state() -> web::Data<AppState> {
        let user = crate::User {
            client_data: crate::ClientData {
                client_name: "test".to_string(),
                birth_date: NaiveDate::from_ymd_opt(2001, 1, 1).unwrap(),
                document_number: "12345678".to_string(),
                country: "Argentina".to_string(),
            },
            balance: Decimal::new(100, 0), // 100.0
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
    async fn test_new_credit_transaction() {
        let state = test_state();

        let payload = json!({
                "client_id": 1,
                "credit_amount": 50.0
        });

        let resp = new_transaction_handler(payload, state, TransactionType::Credit).await;
        assert_eq!(resp.status(), StatusCode::OK);
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body: serde_json::Value = serde_json::from_slice(&body_bytes).expect("json body");
        let balance = Decimal::from_str(body["balance"].as_str().expect("balance as str")).unwrap();
        let prev =
            Decimal::from_str(body["prev_balance"].as_str().expect("prev_balance as str")).unwrap();

        assert_eq!(balance, Decimal::new(150, 0));
        assert_eq!(prev, Decimal::new(100, 0));
    }

    #[actix_web::test]
    async fn test_new_debit_transaction() {
        let state = test_state();

        let payload = json!({
                "client_id": 1,
                "debit_amount": 50.0
        });

        let resp = new_transaction_handler(payload, state, TransactionType::Debit).await;
        assert_eq!(resp.status(), StatusCode::OK);
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body: serde_json::Value = serde_json::from_slice(&body_bytes).expect("json body");
        let balance = Decimal::from_str(body["balance"].as_str().expect("balance as str")).unwrap();
        let prev =
            Decimal::from_str(body["prev_balance"].as_str().expect("prev_balance as str")).unwrap();

        assert_eq!(balance, Decimal::new(50, 0));
        assert_eq!(prev, Decimal::new(100, 0));
    }

    #[actix_web::test]
    async fn test_new_transaction_client_id_not_found() {
        let state = test_state();

        let payload = json!({
                "client_id": 2,
                "credit_amount": 50.0
        });

        let resp = new_transaction_handler(payload, state, TransactionType::Credit).await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");

        assert!(body.contains("not found"));
    }

    #[actix_web::test]
    async fn test_new_transaction_insufficent_funds() {
        let state = test_state();

        let payload = json!({
                "client_id": 1,
                "credit_amount": 100
        });

        let resp = new_transaction_handler(payload, state.clone(), TransactionType::Debit).await;
        assert_eq!(resp.status(), StatusCode::OK);

        let payload = json!({
                "client_id": 1,
                "credit_amount": 0.0001
        });
        let resp = new_transaction_handler(payload, state, TransactionType::Debit).await;
        let body_bytes = to_bytes(resp.into_body()).await.expect("read body");
        let body = String::from_utf8(body_bytes.to_vec()).expect("utf8 body");

        assert!(body.contains("insufficient funds"));
    }
}
