//! The owner's stats panels over `purchaseHistory` and `uniqueCustomers`. LINQ's `OrderBy` is
//! stable and `GroupBy` keeps first-seen key order; `Sum` over ints is checked: `None` where
//! vanilla throws (an overflow, which kicks the requester).

use super::PurchaseDetails;

/// `VendingMachine.max_returned` / `max_processed`.
const MAX_RETURNED: usize = 100;
const MAX_PROCESSED: usize = 10_000;

/// `HistoryCategory`.
pub const HISTORY: i32 = 0;
pub const BEST_SOLD: i32 = 1;
pub const MOST_REVENUE: i32 = 2;

/// Purchases within `seconds` of `now`, newest first (stable on equal timestamps).
fn within(history: &[PurchaseDetails], now: i32, seconds: i32, take: usize) -> Vec<PurchaseDetails> {
    let mut v: Vec<PurchaseDetails> = history.iter().filter(|p| now.wrapping_sub(p.timestamp) <= seconds).copied().collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.timestamp));
    v.truncate(take);
    v
}

fn checked_sum(mut xs: impl Iterator<Item = i32>) -> Option<i32> {
    xs.try_fold(0i32, i32::checked_add)
}

/// Groups of `ps` by `key` in first-seen order.
fn groups<K: PartialEq>(ps: &[PurchaseDetails], key: impl Fn(&PurchaseDetails) -> K) -> Vec<Vec<&PurchaseDetails>> {
    let mut out: Vec<(K, Vec<&PurchaseDetails>)> = Vec::new();
    for p in ps {
        let k = key(p);
        match out.iter_mut().find(|(g, _)| *g == k) {
            Some((_, g)) => g.push(p),
            None => out.push((k, vec![p])),
        }
    }
    out.into_iter().map(|(_, g)| g).collect()
}

/// port: VendingMachine.GetRecentPurchases
pub fn get_recent_purchases(history: &[PurchaseDetails], now: i32, seconds: i32) -> Vec<PurchaseDetails> {
    within(history, now, seconds, MAX_RETURNED)
}

/// port: VendingMachine.GetBestSoldItems — amounts summed per (item, item bp, price bp).
pub fn get_best_sold_items(history: &[PurchaseDetails], now: i32, seconds: i32) -> Option<Vec<PurchaseDetails>> {
    let ps = within(history, now, seconds, MAX_PROCESSED);
    let mut out = Vec::new();
    for g in groups(&ps, |p| (p.item_id, p.item_is_bp, p.price_is_bp)) {
        let amount = checked_sum(g.iter().map(|p| p.amount))?;
        let f = g[0];
        out.push(PurchaseDetails { item_id: f.item_id, amount, price_id: 0, price: 0, timestamp: 0, item_is_bp: f.item_is_bp, price_is_bp: f.price_is_bp });
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.amount));
    out.truncate(MAX_RETURNED);
    Some(out)
}

/// port: VendingMachine.GetMostRevenueGeneratingItems — amounts and prices summed per (item,
/// price item, item bp, price bp).
pub fn get_most_revenue_generating_items(history: &[PurchaseDetails], now: i32, seconds: i32) -> Option<Vec<PurchaseDetails>> {
    let ps = within(history, now, seconds, MAX_PROCESSED);
    let mut out = Vec::new();
    for g in groups(&ps, |p| (p.item_id, p.price_id, p.item_is_bp, p.price_is_bp)) {
        let (amount, price) = (checked_sum(g.iter().map(|p| p.amount))?, checked_sum(g.iter().map(|p| p.price))?);
        let f = g[0];
        out.push(PurchaseDetails { item_id: f.item_id, amount, price_id: f.price_id, price, timestamp: 0, item_is_bp: f.item_is_bp, price_is_bp: f.price_is_bp });
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.price));
    out.truncate(MAX_RETURNED);
    Some(out)
}

/// port: VendingMachine.GetPeakSaleHourTimestamp — the timestamp with the most items sold; -1
/// with none.
pub fn get_peak_sale_hour_timestamp(history: &[PurchaseDetails], now: i32, seconds: i32) -> Option<i64> {
    let ps = within(history, now, seconds, MAX_PROCESSED);
    let mut best: Option<(i32, i32)> = None;
    for g in groups(&ps, |p| p.timestamp) {
        let total = checked_sum(g.iter().map(|p| p.amount))?;
        if best.is_none_or(|(_, t)| total > t) {
            best = Some((g[0].timestamp, total));
        }
    }
    Some(best.map_or(-1, |(ts, _)| i64::from(ts)))
}

/// port: VendingMachine.GetRepeatCustomers
pub fn get_repeat_customers(customers: &[(u64, i32)]) -> i32 {
    customers.iter().filter(|c| c.1 > 1).count() as i32
}

/// port: VendingMachine.GetBestCustomer — the most purchases by one customer.
pub fn get_best_customer(customers: &[(u64, i32)]) -> i32 {
    customers.iter().map(|c| c.1).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(item_id: i32, amount: i32, price_id: i32, price: i32, timestamp: i32) -> PurchaseDetails {
        PurchaseDetails { item_id, amount, price_id, price, timestamp, item_is_bp: false, price_is_bp: false }
    }

    #[test]
    fn recent_purchases_are_newest_first_within_the_window_stable_on_ties() {
        let h = [p(1, 1, 0, 0, 100), p(2, 1, 0, 0, 300), p(3, 1, 0, 0, 300), p(4, 1, 0, 0, 10)];
        let ids: Vec<i32> = get_recent_purchases(&h, 400, 300).iter().map(|x| x.item_id).collect();
        assert_eq!(ids, [2, 3, 1]);
    }

    #[test]
    fn best_sold_sums_per_item_and_keeps_first_seen_order_on_ties() {
        let h = [p(1, 5, 9, 1, 1), p(2, 5, 9, 1, 2), p(1, 2, 8, 1, 3), p(3, 7, 9, 1, 4)];
        let r = get_best_sold_items(&h, 10, 100).map(|v| v.iter().map(|x| (x.item_id, x.amount)).collect::<Vec<_>>());
        // newest first: 3, 1, 2, 1 → groups 3 (7), 1 (7), 2 (5)
        assert_eq!(r, Some(vec![(3, 7), (1, 7), (2, 5)]));
    }

    #[test]
    fn most_revenue_groups_by_price_item_too() {
        let h = [p(1, 1, 9, 10, 1), p(1, 1, 8, 30, 2), p(1, 1, 9, 10, 3)];
        let r = get_most_revenue_generating_items(&h, 10, 100).map(|v| v.iter().map(|x| (x.price_id, x.price)).collect::<Vec<_>>());
        assert_eq!(r, Some(vec![(8, 30), (9, 20)]));
    }

    #[test]
    fn an_overflowing_sum_is_none_and_no_sales_peak_at_minus_one() {
        let h = [p(1, i32::MAX, 0, 0, 1), p(1, 1, 0, 0, 2)];
        assert!(get_best_sold_items(&h, 10, 100).is_none());
        assert_eq!(get_peak_sale_hour_timestamp(&[], 10, 100), Some(-1));
        assert_eq!(get_peak_sale_hour_timestamp(&[p(1, 2, 0, 0, 5), p(1, 3, 0, 0, 7), p(2, 2, 0, 0, 5)], 10, 100), Some(5));
    }
}
