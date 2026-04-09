// Example: Basic skip list usage
use skiplist::SkipList;

fn main() {
    println!("=== Skip List Demo ===\n");
    
    let list = SkipList::new();
    
    println!("Inserting values...");
    let values = vec![(30, "thirty"), (10, "ten"), (20, "twenty"), (5, "five"), (40, "forty")];
    
    for (key, value) in &values {
        list.insert(*key, value.to_string());
        println!("  Inserted {} -> {}", key, value);
    }
    
    println!("\nList size: {}\n", list.len());
    
    println!("Looking up values...");
    for key in &[5, 10, 20, 30, 40, 25] {
        match list.get(key) {
            Some(val) => println!("  {} -> {}", key, val),
            None => println!("  {} -> NOT FOUND", key),
        }
    }
    
    println!("\n=== Demo Complete ===");
}
