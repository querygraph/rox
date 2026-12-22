//! Twenty ordinary functions. Nothing here mentions Rattle.

use std::collections::HashMap;

pub fn clamp_percent(value: u32) -> u32 {
    value.min(100)
}

pub fn is_leap_year(year: u32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn average(values: &[u32]) -> Option<u32> {
    if values.is_empty() {
        return None;
    }
    let mut sum: u64 = 0;
    for &value in values {
        sum += value as u64;
    }
    Some((sum / values.len() as u64) as u32)
}

pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

pub fn find_sorted(items: &[u32], key: u32) -> Option<usize> {
    let mut low = 0;
    let mut high = items.len();
    while low < high {
        let middle = low + (high - low) / 2;
        if items[middle] == key {
            return Some(middle);
        } else if items[middle] < key {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    None
}

pub fn largest(items: &[i32]) -> Option<i32> {
    let mut best = None;
    for &item in items {
        match best {
            Some(b) if b >= item => {}
            _ => best = Some(item),
        }
    }
    best
}

pub fn count_vowels(text: &str) -> usize {
    text.chars().filter(|c| "aeiou".contains(*c)).count()
}

pub fn reverse(bytes: &mut [u8]) {
    let mut i = 0;
    while i < bytes.len() / 2 {
        let j = bytes.len() - 1 - i;
        let saved = bytes[i];
        bytes[i] = bytes[j];
        bytes[j] = saved;
        i += 1;
    }
}

pub fn checksum(bytes: &[u8]) -> u8 {
    let mut sum: u8 = 0;
    for &byte in bytes {
        sum = sum.wrapping_add(byte);
    }
    sum
}

pub fn parse_port(text: &str) -> Option<u16> {
    match text.trim().parse::<u16>() {
        Ok(port) if port != 0 => Some(port),
        _ => None,
    }
}

pub fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or("")
}

pub fn gcd(a: u32, b: u32) -> u32 {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        let rest = a % b;
        a = b;
        b = rest;
    }
    a
}

pub fn fahrenheit(celsius: f64) -> f64 {
    celsius * 9.0 / 5.0 + 32.0
}

pub struct History {
    entries: Vec<String>,
}

impl History {
    pub fn latest(&self) -> Option<&String> {
        self.entries.last()
    }
}

pub fn word_counts(text: &str) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for word in text.split_whitespace() {
        *counts.entry(word.to_string()).or_insert(0) += 1;
    }
    counts
}

pub enum Shape {
    Circle { radius: f64 },
    Rectangle { width: f64, height: f64 },
}

pub fn area(shape: &Shape) -> f64 {
    match shape {
        Shape::Circle { radius } => 3.14159 * radius * radius,
        Shape::Rectangle { width, height } => width * height,
    }
}

pub struct Account {
    pub balance: u64,
}

pub fn withdraw(account: &mut Account, amount: u64) -> bool {
    if amount > account.balance {
        return false;
    }
    account.balance -= amount;
    true
}

pub fn deposit(account: &mut Account, amount: u64) {
    account.balance += amount;
}

pub fn swap_ends(items: &mut [u32]) {
    if items.len() >= 2 {
        let last = items.len() - 1;
        items.swap(0, last);
    }
}

pub fn first_byte(bytes: &[u8]) -> Option<u8> {
    if bytes.is_empty() {
        return None;
    }
    // SAFETY: the slice has at least one byte.
    Some(unsafe { *bytes.get_unchecked(0) })
}
