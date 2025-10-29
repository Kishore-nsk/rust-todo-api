use postgres::{Client, NoTls};
use postgres::Error as PostgresError;
use std::net::{TcpListener, TcpStream};
use std::io::{Read, Write};
use std::env;
use dotenv::dotenv;

#[macro_use]
extern crate serde_derive;

#[derive(Serialize, Deserialize)]
struct Todo {
    id: Option<i32>,
    task: String,
    description: String,
}

// const DB_URL: &str = env::var("DATABASE_URL");

const OK_RESPONSE: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n";
const NOT_FOUND: &str = "HTTP/1.1 404 NOT FOUND\r\n\r\n";
const INTERNAL_SERVER_ERROR: &str = "HTTP/1.1 500 INTERNAL SERVER ERROR\r\n\r\n";


fn main() {
    if let Err(e) = set_database() {
        println!("Error: {e}");
        return;
    }

    let listener = TcpListener::bind(format!("0.0.0.0:8080")).unwrap();
    println!("Server started at port 8080");

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                handle_client(stream);
            }
            Err(e) => {
                println!("Error: {e}");
            }
        }
    }
}

fn get_db_url() -> String {
    dotenv().ok();
    env::var("DATABASE_URL").expect("DATABASE URL not set")
}

fn handle_client(mut stream: TcpStream) {
    let mut buffer = [0; 1024];
    let mut request = String::new();

    match stream.read(&mut buffer) {
        Ok(size) => {
            request.push_str(String::from_utf8_lossy(&buffer[..size]).as_ref());

            let (status_line, content) = match &*request {
                r if r.starts_with("POST /todos") => handle_post_request(r),
                r if r.starts_with("GET /todos/") => handle_get_request(r),
                r if r.starts_with("GET /todos") => handle_get_all_request(r),
                r if r.starts_with("PUT /todos/") => handle_put_request(r),
                r if r.starts_with("DELETE /todos/") => handle_delete_request(r),
                _ => (NOT_FOUND.to_string(), "404 NOT FOUND".to_string()),
            };

            stream.write_all(format!("{}{}", status_line, content).as_bytes()).unwrap();
        }
        Err(e) => {
            println!("Error: {e}");
        }
    }
}

//CONTROLELRS:

fn handle_post_request(request: &str) -> (String, String) {
    match (get_request_body(&request), Client::connect(&get_db_url(), NoTls)) {
        (Ok(todo), Ok(mut client)) => {
            client.execute("INSERT INTO todos (task, description) VALUES ($1, $2)", &[&todo.task, &todo.description]).unwrap();

            (OK_RESPONSE.to_string(), "Todo added".to_string())            
        }
        _ => (INTERNAL_SERVER_ERROR.to_string(), "Error".to_string()),
    }
}

fn handle_get_request(request: &str) -> (String, String) {
    match (get_id(&request).parse::<i32>(), Client::connect(&get_db_url(), NoTls)) {
        (Ok(id), Ok(mut client)) => {
            match client.query_one("SELECT * FROM todos WHERE id = $1", &[&id]) {
                Ok(row) => {
                    let todo = Todo {
                        id: row.get(0),
                        task: row.get(1),
                        description: row.get(2),
                    };

                    (OK_RESPONSE.to_string(), serde_json::to_string(&todo).unwrap())

                }
                _ => (NOT_FOUND.to_string(), "Todo not found".to_string()),
            }
        }
        _ => (INTERNAL_SERVER_ERROR.to_string(), "Error".to_string())
    }
}

fn handle_get_all_request(request: &str) -> (String, String) {
    match Client::connect(&get_db_url(), NoTls) {
        Ok(mut client) => {
            let mut todos = Vec::new();
            for row in client.query("SELECT * FROM todos", &[]).unwrap() {
                todos.push(Todo {
                    id: row.get(0),
                    task: row.get(1),
                    description: row.get(2),
                });
            }
            (OK_RESPONSE.to_string(), serde_json::to_string(&todos).unwrap())            
        }
        _ => (INTERNAL_SERVER_ERROR.to_string(), "Error".to_string()),
    }
}

fn handle_put_request(request: &str) -> (String, String) {
    match (
        get_id(&request).parse::<i32>(),
        get_request_body(&request),
        Client::connect(&get_db_url(), NoTls),
    ) {
        (Ok(id), Ok(todo), Ok(mut client)) => {
            client.execute("UPDATE todos SET task = $1, description = $2 WHERE id = $3", &[&todo.task, &todo.description, &id]).unwrap();
            (OK_RESPONSE.to_string(), "Todo updated".to_string())
        }
        _ => (INTERNAL_SERVER_ERROR.to_string(), "Error".to_string()),
    }
}

fn handle_delete_request(request: &str)  -> (String, String) {
    match (get_id(&request).parse::<i32>(), Client::connect(&get_db_url(), NoTls)) {
        (Ok(id), Ok(mut client)) => {
            let rows_affected = client.execute("DELETE FROM todos WHERE id = $1", &[&id]).unwrap();

            if rows_affected == 0 {
                return (NOT_FOUND.to_string(), "todo not found".to_string());
            }

            (OK_RESPONSE.to_string(), "todo deleted".to_string())
        }
        _ => (INTERNAL_SERVER_ERROR.to_string(), "Error".to_string()),
    }
}

fn get_id(request: &str) -> &str {
    request.split("/").nth(2).unwrap_or_default().split_whitespace().next().unwrap_or_default()
}

fn get_request_body(request: &str) -> Result<Todo, serde_json::Error> {
    serde_json::from_str(request.split("\r\n\r\n").last().unwrap_or_default())
}

fn set_database() -> Result<(), PostgresError> {
    let mut client = Client::connect(&get_db_url(), NoTls)?;

    client.batch_execute("
     CREATE TABLE IF NOT EXISTS todos (
      id          SERIAL PRIMARY KEY,
      task        VARCHAR NOT NULL,
      description VARCHAR NOT NULL
      )"
    )?;
    Ok(())
}

