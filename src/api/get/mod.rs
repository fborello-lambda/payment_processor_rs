use actix_web::{HttpResponse, web};
use serde_json::json;

mod client_balance;
use client_balance::client_balance_handler;

use crate::AppState;

pub async fn get_methods() -> HttpResponse {
    HttpResponse::Ok().json(json!({
        "API_VERSION": crate::api::API_VERSION,
        "methods": ["check", "client_balance/{client_id}"]
    }))
}

pub async fn get_dispatch(path: web::Path<String>, _state: web::Data<AppState>) -> HttpResponse {
    match path.as_str() {
        "check" => HttpResponse::Ok().body("GET OK"),
        _ => HttpResponse::NotFound().body("unknown method"),
    }
}

pub async fn get_dispatch_with_param(
    path: web::Path<(String, String)>,
    _state: web::Data<AppState>,
) -> HttpResponse {
    let (method, param) = path.into_inner();

    match method.as_str() {
        "client_balance" => client_balance_handler(_state, param).await,
        _ => HttpResponse::NotFound().body("unknown method"),
    }
}
