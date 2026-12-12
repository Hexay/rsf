//! `TMP_TextProcessingStack<T>` and `TMP_FontStyleStack`.

use std::cell::RefCell;
use std::rc::Rc;

use crate::types::style;

/// A C# struct around an array: copying the stack (a saved word-wrap state does) copies the index but
/// SHARES the items, so a later write through either copy shows in both. `Clone` keeps that aliasing;
/// only a growing `push` gives one copy an array of its own, as `Array.Resize` does.
#[derive(Clone, Debug, Default)]
pub struct Stack<T> {
    items: Rc<RefCell<Vec<T>>>,
    pub index: i32,
    default_item: T,
    capacity: i32,
    rollover_size: i32,
    count: i32,
}

impl<T: Clone + Default> Stack<T> {
    pub fn new(capacity: usize) -> Self {
        Self { items: Rc::new(RefCell::new(vec![T::default(); capacity])), capacity: capacity as i32, ..Self::default() }
    }

    pub fn with_rollover(capacity: usize, rollover_size: i32) -> Self {
        Self { rollover_size, ..Self::new(capacity) }
    }

    pub fn count(&self) -> i32 {
        self.count
    }

    /// port: TMP_TextProcessingStack.Clear
    pub fn clear(&mut self) {
        self.index = 0;
        self.count = 0;
    }

    /// port: TMP_TextProcessingStack.SetDefault
    pub fn set_default(&mut self, item: T) {
        if self.items.borrow().is_empty() {
            self.capacity = 4;
            self.items = Rc::new(RefCell::new(vec![T::default(); 4]));
            self.default_item = T::default();
        }
        self.items.borrow_mut()[0] = item;
        self.index = 1;
        self.count = 1;
    }

    /// port: TMP_TextProcessingStack.Add
    pub fn add(&mut self, item: T) {
        let mut items = self.items.borrow_mut();
        if (self.index as usize) < items.len() {
            items[self.index as usize] = item;
            self.index += 1;
        }
    }

    /// port: TMP_TextProcessingStack.Remove
    pub fn remove(&mut self) -> T {
        self.index -= 1;
        self.count -= 1;
        if self.index <= 0 {
            self.count = 0;
            self.index = 1;
            return self.items.borrow()[0].clone();
        }
        self.items.borrow()[self.index as usize - 1].clone()
    }

    /// port: TMP_TextProcessingStack.Push
    pub fn push(&mut self, item: T) {
        if self.index == self.capacity {
            self.capacity *= 2;
            if self.capacity == 0 {
                self.capacity = 4;
            }
            let mut grown = self.items.borrow().clone();
            grown.resize(self.capacity as usize, T::default());
            self.items = Rc::new(RefCell::new(grown));
        }
        self.items.borrow_mut()[self.index as usize] = item;
        if self.rollover_size == 0 {
            self.index += 1;
            self.count += 1;
        } else {
            self.index = (self.index + 1) % self.rollover_size;
            self.count = if self.count < self.rollover_size { self.count + 1 } else { self.rollover_size };
        }
    }

    /// port: TMP_TextProcessingStack.Pop
    pub fn pop(&mut self) -> T {
        if self.index == 0 && self.rollover_size == 0 {
            return T::default();
        }
        if self.rollover_size == 0 {
            self.index -= 1;
        } else {
            self.index = (self.index - 1) % self.rollover_size;
            self.index = if self.index < 0 { self.index + self.rollover_size } else { self.index };
        }
        let result = std::mem::replace(&mut self.items.borrow_mut()[self.index as usize], self.default_item.clone());
        self.count = if self.count > 0 { self.count - 1 } else { 0 };
        result
    }

    /// port: TMP_TextProcessingStack.Peek
    pub fn peek(&self) -> T {
        if self.index == 0 {
            return self.default_item.clone();
        }
        self.items.borrow()[self.index as usize - 1].clone()
    }

    /// port: TMP_TextProcessingStack.CurrentItem
    pub fn current_item(&self) -> T {
        let at = if self.index > 0 { self.index as usize - 1 } else { 0 };
        self.items.borrow()[at].clone()
    }

    /// port: TMP_TextProcessingStack.PreviousItem
    pub fn previous_item(&self) -> T {
        let at = if self.index > 1 { self.index as usize - 2 } else { 0 };
        self.items.borrow()[at].clone()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FontStyleStack {
    pub bold: u8,
    pub italic: u8,
    pub underline: u8,
    pub strikethrough: u8,
    pub highlight: u8,
    pub superscript: u8,
    pub subscript: u8,
    pub uppercase: u8,
    pub lowercase: u8,
    pub smallcaps: u8,
}

impl FontStyleStack {
    /// port: TMP_FontStyleStack.Clear
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// SmallCaps has no counter in the original either.
    fn counter(&mut self, s: i32) -> Option<&mut u8> {
        Some(match s {
            style::BOLD => &mut self.bold,
            style::ITALIC => &mut self.italic,
            style::UNDERLINE => &mut self.underline,
            style::UPPER_CASE => &mut self.uppercase,
            style::LOWER_CASE => &mut self.lowercase,
            style::STRIKETHROUGH => &mut self.strikethrough,
            style::SUPERSCRIPT => &mut self.superscript,
            style::SUBSCRIPT => &mut self.subscript,
            style::HIGHLIGHT => &mut self.highlight,
            _ => return None,
        })
    }

    /// port: TMP_FontStyleStack.Add
    pub fn add(&mut self, s: i32) -> u8 {
        match self.counter(s) {
            Some(c) => {
                *c = c.wrapping_add(1);
                *c
            }
            None => 0,
        }
    }

    /// port: TMP_FontStyleStack.Remove
    pub fn remove(&mut self, s: i32) -> u8 {
        match self.counter(s) {
            Some(c) => {
                *c = if *c > 1 { *c - 1 } else { 0 };
                *c
            }
            None => 0,
        }
    }
}
