// Example: Async skip list usage with Tokio
use skiplist::SkipListAsync;

#[tokio::main]
async fn main() {
    println!("=== Async Skip List Demo ===\n");
    
    let list = SkipListAsync::new();
    
    println!("Inserting values asynchronously...");
    let values = vec![(100, "hundred"), (50, "fifty"), (75, "seventy-five"), (25, "twenty-five")];
    
    for (key, value) in &values {
        list.insert(*key, value.to_string()).await;
        println!("  Inserted {} -> {}", key, value);
    }
    
    println!("\nLooking up values...");
    for key in &[25, 50, 75, 100] {
        match list.inner().get(key) {
            Some(val) => println!("  {} -> {}", key, val),
            None => println!("  {} -> NOT FOUND", key),
        }
    }
    
    println!("\n=== Async Demo Complete ===");
}
