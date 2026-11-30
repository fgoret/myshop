//! Front-office KPIs (ADR, RevPAR, occupancy) for hotels.
//! Ported from spider6 `acctutils.HotelKPI`.

use chrono::NaiveDate;
use rust_decimal::Decimal;

/// One day of front-office performance data.
/// Mirrors `HotelKPI.DailyResult`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyResult {
    /// The reporting date.
    pub date: NaiveDate,
    /// Total rooms available for sale (excluding out-of-order).
    pub rooms_available: i32,
    /// Number of room nights actually sold; must be <= `rooms_available`.
    pub rooms_sold: i32,
    /// Booking revenue generated that day.
    pub revenue: Decimal,
}

/// Period KPIs aggregated from daily results.
/// Mirrors `case class HotelKPI(results)`.
#[derive(Debug, Clone, PartialEq)]
pub struct HotelKPI {
    results: Vec<DailyResult>,
}

impl HotelKPI {
    /// Construct from a list of daily results. Mirrors the `HotelKPI`
    /// case-class constructor.
    pub fn new(results: Vec<DailyResult>) -> Self {
        Self { results }
    }

    /// Total booking revenue across all days. Mirrors `totalRevenue`.
    pub fn total_revenue(&self) -> Decimal {
        self.results
            .iter()
            .fold(Decimal::ZERO, |acc, d| acc + d.revenue)
    }

    /// Total available rooms across all days. Mirrors `totalAvailable`.
    pub fn total_available(&self) -> i32 {
        self.results.iter().map(|d| d.rooms_available).sum()
    }

    /// Total room nights sold across all days. Mirrors `totalSold`.
    pub fn total_sold(&self) -> i32 {
        self.results.iter().map(|d| d.rooms_sold).sum()
    }

    // ── Instance KPIs (delegate to the stateless helpers below) ──────────

    /// Occupancy percentage for the entire period.
    /// Mirrors the instance `occupancyPC`.
    pub fn occupancy_pc(&self) -> Decimal {
        Self::occupancy_pc_value(self.total_sold(), self.total_available())
    }

    /// Average Daily Rate for the entire period.
    /// Mirrors the instance `averageDailyRate`.
    pub fn average_daily_rate(&self) -> Decimal {
        Self::average_daily_rate_value(&self.total_revenue(), self.total_sold())
    }

    /// Revenue Per Available Room for the entire period.
    /// Mirrors the instance `revPerAvailableRoom`.
    pub fn rev_per_available_room(&self) -> Decimal {
        Self::rev_per_available_room_value(&self.total_revenue(), self.total_available())
    }

    // ── Stateless helpers (callable without constructing a HotelKPI) ────

    /// Occupancy percentage from raw values.
    /// Mirrors the companion-object `occupancyPC(roomNights, availableRooms)`.
    pub fn occupancy_pc_value(room_nights: i32, available_rooms: i32) -> Decimal {
        if available_rooms > 0 {
            Decimal::from(room_nights as i64) / Decimal::from(available_rooms as i64)
                * Decimal::new(100, 0)
        } else {
            Decimal::ZERO
        }
    }

    /// Average Daily Rate from raw values.
    /// Mirrors the companion-object `averageDailyRate(totalRevenue, roomNights)`.
    pub fn average_daily_rate_value(total_revenue: &Decimal, room_nights: i32) -> Decimal {
        if room_nights > 0 {
            *total_revenue / Decimal::from(room_nights as i64)
        } else {
            Decimal::ZERO
        }
    }

    /// Revenue Per Available Room from raw values.
    /// Mirrors the companion-object `revPerAvailableRoom(totalRevenue, availableRooms)`.
    pub fn rev_per_available_room_value(total_revenue: &Decimal, available_rooms: i32) -> Decimal {
        if available_rooms > 0 {
            *total_revenue / Decimal::from(available_rooms as i64)
        } else {
            Decimal::ZERO
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::RoundingStrategy;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    fn day(date: &str, available: i32, sold: i32, revenue: &str) -> DailyResult {
        DailyResult {
            date: date.parse().unwrap(),
            rooms_available: available,
            rooms_sold: sold,
            revenue: d(revenue),
        }
    }

    fn basic() -> Vec<DailyResult> {
        vec![
            day("2026-07-01", 100, 80, "40000"),
            day("2026-07-02", 100, 90, "45000"),
            day("2026-07-03", 100, 70, "35000"),
        ]
    }

    // ── totalRevenue ──

    #[test]
    fn total_revenue_sums() {
        let kpi = HotelKPI::new(basic());
        assert_eq!(kpi.total_revenue(), d("120000"));
    }

    #[test]
    fn total_revenue_empty() {
        let kpi = HotelKPI::new(vec![]);
        assert_eq!(kpi.total_revenue(), Decimal::ZERO);
    }

    #[test]
    fn total_revenue_zero_days() {
        let kpi = HotelKPI::new(vec![day("2026-07-01", 50, 0, "0")]);
        assert_eq!(kpi.total_revenue(), Decimal::ZERO);
    }

    // ── totalAvailable ──

    #[test]
    fn total_available_sums() {
        let kpi = HotelKPI::new(basic());
        assert_eq!(kpi.total_available(), 300);
    }

    #[test]
    fn total_available_empty() {
        let kpi = HotelKPI::new(vec![]);
        assert_eq!(kpi.total_available(), 0);
    }

    // ── occupancyPC ──

    #[test]
    fn occupancy_pc_correct() {
        let kpi = HotelKPI::new(basic());
        assert_eq!(kpi.occupancy_pc(), d("80"));
    }

    #[test]
    fn occupancy_pc_full() {
        let kpi = HotelKPI::new(vec![day("2026-07-01", 30, 30, "90000")]);
        assert_eq!(kpi.occupancy_pc(), d("100"));
    }

    #[test]
    fn occupancy_pc_zero_sold() {
        let kpi = HotelKPI::new(vec![day("2026-07-01", 50, 0, "0")]);
        assert_eq!(kpi.occupancy_pc(), Decimal::ZERO);
    }

    #[test]
    fn occupancy_pc_empty() {
        let kpi = HotelKPI::new(vec![]);
        assert_eq!(kpi.occupancy_pc(), Decimal::ZERO);
    }

    // ── averageDailyRate ──

    #[test]
    fn adr_correct() {
        let kpi = HotelKPI::new(basic());
        assert_eq!(kpi.average_daily_rate(), d("500"));
    }

    #[test]
    fn adr_no_rooms_sold() {
        let kpi = HotelKPI::new(vec![day("2026-07-01", 50, 0, "0")]);
        assert_eq!(kpi.average_daily_rate(), Decimal::ZERO);
    }

    #[test]
    fn adr_empty() {
        let kpi = HotelKPI::new(vec![]);
        assert_eq!(kpi.average_daily_rate(), Decimal::ZERO);
    }

    #[test]
    fn adr_full_occupancy() {
        let kpi = HotelKPI::new(vec![day("2026-07-01", 30, 30, "90000")]);
        assert_eq!(kpi.average_daily_rate(), d("3000"));
    }

    // ── revPerAvailableRoom ──

    #[test]
    fn revpar_correct() {
        let kpi = HotelKPI::new(basic());
        assert_eq!(kpi.rev_per_available_room(), d("400"));
    }

    #[test]
    fn revpar_no_available() {
        let kpi = HotelKPI::new(vec![]);
        assert_eq!(kpi.rev_per_available_room(), Decimal::ZERO);
    }

    #[test]
    fn revpar_equals_adr_when_full() {
        let kpi = HotelKPI::new(vec![day("2026-07-01", 30, 30, "90000")]);
        assert_eq!(kpi.rev_per_available_room(), kpi.average_daily_rate());
    }

    #[test]
    fn revpar_le_adr() {
        let kpi = HotelKPI::new(basic());
        assert!(kpi.rev_per_available_room() <= kpi.average_daily_rate());
    }

    #[test]
    fn revpar_identity() {
        let kpi = HotelKPI::new(basic());
        let expected = kpi.average_daily_rate() * kpi.occupancy_pc() / Decimal::new(100, 0);
        assert_eq!(kpi.rev_per_available_room(), expected);
    }

    // ── totals match daily sums ──

    #[test]
    fn totals_match_daily_sums() {
        let data = basic();
        let kpi = HotelKPI::new(data.clone());
        assert_eq!(
            kpi.total_revenue(),
            data.iter().map(|d| d.revenue).sum::<Decimal>()
        );
        assert_eq!(
            kpi.total_available(),
            data.iter().map(|d| d.rooms_available).sum::<i32>()
        );
    }

    // ── real-world scenarios ──

    #[test]
    fn single_day_partial_occupancy() {
        let kpi = HotelKPI::new(vec![day("2026-08-15", 50, 35, "70000")]);
        assert_eq!(kpi.total_revenue(), d("70000"));
        assert_eq!(kpi.total_available(), 50);
        assert_eq!(kpi.occupancy_pc(), d("70"));
        assert_eq!(kpi.average_daily_rate(), d("2000"));
        assert_eq!(kpi.rev_per_available_room(), d("1400"));
    }

    #[test]
    fn multi_day_varying_rooms() {
        let kpi = HotelKPI::new(vec![
            day("2026-09-01", 80, 60, "30000"),
            day("2026-09-02", 75, 50, "25000"),
        ]);
        assert_eq!(kpi.total_revenue(), d("55000"));
        assert_eq!(kpi.total_available(), 155);
        // 110/155 * 100 ≈ 70.97 → rounds to 71
        let occ_rounded = kpi
            .occupancy_pc()
            .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
        assert_eq!(occ_rounded, d("71"));
    }

    // ── stateless helpers (callable without a HotelKPI instance) ──

    #[test]
    fn occupancy_pc_value_helper() {
        assert_eq!(HotelKPI::occupancy_pc_value(240, 300), d("80"));
        assert_eq!(HotelKPI::occupancy_pc_value(0, 0), Decimal::ZERO);
    }

    #[test]
    fn average_daily_rate_value_helper() {
        assert_eq!(
            HotelKPI::average_daily_rate_value(&d("120000"), 240),
            d("500")
        );
        assert_eq!(
            HotelKPI::average_daily_rate_value(&d("120000"), 0),
            Decimal::ZERO
        );
    }

    #[test]
    fn rev_per_available_room_value_helper() {
        assert_eq!(
            HotelKPI::rev_per_available_room_value(&d("120000"), 300),
            d("400")
        );
        assert_eq!(
            HotelKPI::rev_per_available_room_value(&d("120000"), 0),
            Decimal::ZERO
        );
    }
}
