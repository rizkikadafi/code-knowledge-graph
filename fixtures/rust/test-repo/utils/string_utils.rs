use std::collections::HashMap;

pub struct StringUtils;

impl StringUtils {
    pub fn sanitize(input: &str) -> String {
        // Import inside method
        use std::ascii::AsciiExt;
        
        input.chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect::<String>()
            .trim()
            .to_lowercase()
    }
    
    pub fn titleize(input: &str) -> String {
        // Import inside method
        use std::char;
        
        input
            .split_whitespace()
            .map(|word| {
                let mut chars: Vec<char> = word.chars().collect();
                if let Some(first_char) = chars.first_mut() {
                    *first_char = first_char.to_uppercase().next().unwrap();
                }
                chars.into_iter().collect::<String>()
            })
            .collect::<Vec<String>>()
            .join(" ")
    }
    
    pub fn word_count(input: &str) -> HashMap<String, usize> {
        // Import inside method
        use std::collections::HashMap;
        
        let mut counts = HashMap::new();
        for word in input.split_whitespace() {
            let clean_word = word.to_lowercase();
            *counts.entry(clean_word).or_insert(0) += 1;
        }
        counts
    }
}

pub struct NumberUtils;

impl NumberUtils {
    pub fn fibonacci(n: u32) -> u64 {
        // Import inside method
        use std::collections::HashMap;
        
        fn fib_memo(n: u32, memo: &mut HashMap<u32, u64>) -> u64 {
            if let Some(&result) = memo.get(&n) {
                return result;
            }
            
            let result = match n {
                0 => 0,
                1 => 1,
                _ => fib_memo(n - 1, memo) + fib_memo(n - 2, memo),
            };
            
            memo.insert(n, result);
            result
        }
        
        let mut memo = HashMap::new();
        fib_memo(n, &mut memo)
    }
    
    pub fn is_prime(n: u64) -> bool {
        // Import inside method
        use std::cmp;
        
        if n < 2 {
            return false;
        }
        
        let sqrt_n = (n as f64).sqrt() as u64;
        for i in 2..=sqrt_n {
            if n % i == 0 {
                return false;
            }
        }
        true
    }
    
    pub fn gcd(a: u64, b: u64) -> u64 {
        // Import inside method
        use std::mem;
        
        let mut a = a;
        let mut b = b;
        
        while b != 0 {
            let temp = b;
            b = a % b;
            a = temp;
        }
        a
    }
}

pub fn format_bytes(bytes: u64) -> String {
    // Function-level scoped import
    use std::fmt;
    
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit_index = 0;
    
    while size >= 1024.0 && unit_index < UNITS.len() - 1 {
        size /= 1024.0;
        unit_index += 1;
    }
    
    format!("{:.2} {}", size, UNITS[unit_index])
}

pub fn current_timestamp() -> u64 {
    // Function-level scoped import
    use std::time::{SystemTime, UNIX_EPOCH};
    
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}