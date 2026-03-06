<h1 align=center>💳 Payment Processor 🦀</h1>

# Why

The fire starter of this project was the Challenge proposed. But i've never used Actix Web before, so it was a great opportunity to learn it out.

Also, it's been a while since i last used Rust, so i took this project as side project to get back into the language and its ecosystem and have fun doing it.

# What

Constraint: 
> El challenge consiste en realizar un “mini procesador de pagos” con la 
capacidad de llevar el saldo de los clientes en memoria y persistirlos (cuando 
se solicite) en un archivo.

Initially i thought about using PostgreSQL, but since the constraint is keeping the clients' balance in memory it should be easier to handle with a HashMap.
A `Mutex` is needed to handle concurrent access to the HashMap, since Actix Web is asynchronous and can handle multiple requests at the same time. 
`Arc` seems to be the best option to share the HashMap across multiple threads. 
`web::Data` already wraps the data in an `Arc`, so we can just wrap the HashMap in a `Mutex` and then wrap that in `web::Data`. (https://docs.rs/crate/actix-web/4.13.0/source/src/data.rs#19)

I've written some tests for each endpoint, and left some comments throughout the code with explanations of the implementation and some thoughts about it.

# How

Just by doing:

```sh
cargo run
```

And then it will start the server at `http://localhost:8080`.

If you want to run the tests, just do:

```sh
cargo test
```

If you want to auto-reload the server when you make changes to the code, you can use `cargo watch`:

```sh
cargo watch -x run
```

[cargo-watch - crates.io: Rust Package Registry](https://crates.io/crates/cargo-watch)


## Using Requestly

It's the first time i use Requestly, and it seems to be a great tool for testing APIs. I've just implemented some basic manual tests, but it would be interesting to automate them in the future.

The `collections` for PostMan and Requestly are in the `collections` folder, you can import them in the respective tools.

![Requestly](./requestly.png)

# Improvements

- Autogenerate API documentation from code comments
    - Maybe Swagger/OpenAPI spec?
    - https://crates.io/crates/utoipa-swagger-ui
- Better error handling, we shouldn't bubble up internal errors. That would result in a crash.
    - Implement a `clippy.toml` that is strict with unhandled panics. [Configuration - Clippy Documentation](https://doc.rust-lang.org/clippy/configuration.html)
- Analyze which DB to use, maybe POSTGRESQL as a starting point. TigerBeetle seems interesting, i always wanted to try it out, but it seems to be more of a ledger than a general purpose DB.
    - Since it's a microservice, maybe we can use a in-memory DB like Redis, and then persist the data to disk when needed. That would allow us to keep the data in memory and also have persistence.
- Use a config_file for constants like `ALLOWED_AGE` and `ALLOWED_COUNTRIES`, instead of hardcoding them in the code.
- Dockerfile or Integration with the microservice architecture, to make it easier to run and test the service in a local environment as part of the whole system.

# Resources

- [Actix Web](https://actix.rs/)
- [Testing | Actix Web](https://actix.rs/docs/testing)
- [Databases | Actix Web](https://actix.rs/docs/databases)
- [Extractors | Actix Web](https://actix.rs/docs/extractors#application-state-extractor)
- [Shared state | Tokio - An asynchronous Rust runtime](https://tokio.rs/tokio/tutorial/shared-state#on-using-stdsyncmutex)
    - **Restructure your code to not hold the lock across an .await
        The safest way to handle a mutex is to wrap it in a struct, and lock the mutex only inside non-async methods on that struct.**
- [Shared mutable state in Rust – Alice Ryhl](https://draft.ryhl.io/blog/shared-mutable-state/)
- [tempfile - crates.io: Rust Package Registry](https://crates.io/crates/tempfile)
