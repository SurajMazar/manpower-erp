//! The ledger: balance, approval, posting, reversal, settlement, closing and statements.
mod common;
use common::*;
async fn t() -> T { start("accounting", 2).await }
async fn acc(t: &T, org: Uuid, code: &str) -> String { sqlx::query_scalar::<_, Uuid>("select id from accounts where org_id = $1 and code = $2").bind(org).bind(code).fetch_one(&t.app.sys).await.unwrap().to_string() }
async fn journal(t: &T, org: Uuid, amount: &str) -> Value { json!({"type": "payment", "date": today(0), "narration": "Office rent", "lines": [{"accountId": acc(t, org, "5200").await, "debit": amount}, {"accountId": acc(t, org, "1210").await, "credit": amount}]}) }
fn total(r: &Value) -> &Value { r["rows"].as_array().unwrap().iter().find(|x| x["account"] == "Total").unwrap_or_else(|| panic!("no total in {r}")) }
/// Two more people who may approve: the demo organization has one accountant.
async fn approver(t: &T, n: &str) -> U {
    let admin = t.demo("admin").await;
    let role = t.get(&admin, "/roles").await.ok()["items"].as_array().unwrap().iter().find(|r| r["name"] == "Accountant").unwrap()["id"].clone();
    let mail = format!("{n}-{}@example.com", unique().to_lowercase());
    let id = t.post(&admin, "/users", json!({"email": mail, "name": n, "roleIds": [role]})).await.id();
    sqlx::query("update users set status = 'active' where id = $1").bind(id).execute(&t.app.sys).await.unwrap();
    t.user(&mail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voucher_is_balanced_approved_by_someone_else_and_then_final() {
    let t = t().await;
    let (a, cash, b) = (t.demo("accountant").await, t.demo("cashier").await, approver(&t, "approver").await);
    let mut bad = journal(&t, a.org, "100.00").await; bad["lines"][1]["credit"] = json!("99.99");
    assert!(t.post(&a, "/accounting/vouchers", bad).await.is(422)["fields"]["lines"].as_str().unwrap().contains("equal"));
    let mut group = journal(&t, a.org, "1").await; group["lines"][0]["accountId"] = json!(acc(&t, a.org, "5000").await);
    assert_eq!(t.post(&a, "/accounting/vouchers", group).await.status, 422, "groups take no entries");
    let mut fine = journal(&t, a.org, "1").await; for (l, k) in [(0, "debit"), (1, "credit")] { fine["lines"][l][k] = json!("1.005"); }
    assert_eq!(t.post(&a, "/accounting/vouchers", fine).await.status, 422, "no fractions of a paisa");
    let v = t.post(&a, "/accounting/vouchers", journal(&t, a.org, "25000.50").await).await.id();
    let p = |x: &str| format!("/accounting/vouchers/{v}/{x}");
    assert_eq!(t.post(&a, &p("post"), Value::Null).await.status, 409, "not approved");
    assert_eq!(t.post(&a, &p("submit"), Value::Null).await.ok()["status"], "submitted");
    assert_eq!(t.post(&a, &p("decision"), json!({"approve": true})).await.status, 400, "not by its author");
    assert_eq!(t.post(&cash, &p("decision"), json!({"approve": true})).await.status, 403);
    assert_eq!(t.post(&b, &p("decision"), json!({"approve": true})).await.ok()["status"], "approved");
    let path = p("post");
    let (x, y) = tokio::join!(t.post(&a, &path, Value::Null), t.post(&b, &path, Value::Null));
    let mut s = [x.status, y.status]; s.sort_unstable();
    assert_eq!(s, [200, 409], "posted once");
    assert_eq!(t.post(&a, &p("cancel"), json!({"reason": "x"})).await.status, 409);
    for q in ["update vouchers set total = 1 where status = 'posted'", "delete from vouchers where status = 'posted'", "update voucher_lines set debit = debit + 1 where debit > 0", "delete from voucher_lines"] {
        let mut tx = t.app.tx(a.org).await.unwrap();
        let r = sqlx::query(q).execute(&mut *tx).await;
        assert!(r.is_err(), "the database refuses: {q}");
    }
    let r = t.post(&b, &p("reverse"), json!({"reason": "Wrong account"})).await.id();
    assert_eq!(t.post(&b, &p("reverse"), json!({"reason": "again"})).await.status, 409);
    let old = t.get(&a, &format!("/accounting/vouchers/{v}")).await.ok();
    assert_eq!((old["status"].as_str(), old["reversed_by_id"].as_str()), (Some("posted"), Some(r.to_string().as_str())), "the original stays in the ledger");
    assert!(t.get(&a, &p("pdf")).await.bytes.starts_with(b"%PDF"));
}
#[tokio::test(flavor = "multi_thread")]
async fn large_vouchers_need_two_approvals() {
    let t = t().await;
    let (a, b, c) = (t.demo("accountant").await, approver(&t, "first").await, approver(&t, "second").await);
    let v = t.post(&a, "/accounting/vouchers", journal(&t, a.org, "1500000").await).await.id();
    let p = |x: &str| format!("/accounting/vouchers/{v}/{x}");
    t.post(&a, &p("submit"), Value::Null).await.ok();
    assert_eq!(t.post(&b, &p("decision"), json!({"approve": true})).await.ok()["status"], "submitted");
    assert!(t.post(&b, &p("decision"), json!({"approve": true})).await.status >= 400, "one person counts once");
    assert_eq!(t.post(&c, &p("decision"), json!({"approve": true})).await.ok()["status"], "approved");
    t.post(&a, &p("cancel"), json!({"reason": "Test"})).await.ok();
}
#[tokio::test(flavor = "multi_thread")]
async fn invoices_receipts_refunds_and_statements_agree() {
    let t = t().await;
    let (a, m) = (t.demo("accountant").await, t.demo("manager").await);
    let who = t.candidate(&m).await;
    let inv = |amount: &'static str| { let (t, a) = (&t, a.clone()); async move {
        let i = t.post(&a, "/accounting/invoices", json!({"kind": "sales", "partyType": "candidates", "partyId": who, "date": today(0), "dueOn": today(15), "currency": "NPR", "lines": [{"description": "Service fee", "accountId": acc(t, a.org, "4200").await, "quantity": "1", "unitPrice": amount}]})).await.id();
        t.post(&a, &format!("/accounting/invoices/{i}/post"), Value::Null).await.ok(); i } };
    let i = inv("10000").await;
    let cash = acc(&t, a.org, "1110").await;
    let pay = |amount: &str, alloc: &str, key: &str| json!({"kind": "receipt", "partyType": "candidates", "partyId": who, "date": today(0), "accountId": cash, "currency": "NPR", "amount": amount, "method": "cash", "purpose": "invoice", "allocations": [{"invoiceId": i, "amount": alloc}], "reference": key});
    assert_eq!(t.post(&a, "/accounting/settlements", pay("4000", "3000", "a")).await.status, 422, "the whole amount is divided");
    assert_eq!(t.post(&a, "/accounting/settlements", pay("10001", "10001", "a")).await.status, 422, "not more than is owed");
    let key = unique();
    let send = || { let r = t.request(Some(&a), "POST", "/accounting/settlements").header("content-type", "application/json").header("idempotency-key", &key).body(pay("4000", "4000", "b").to_string().into()).unwrap(); t.raw(r, a.ip) };
    let (x, y) = (send().await.ok(), send().await.ok());
    assert_eq!(x["id"], y["id"], "a repeated request is one receipt");
    let (r1, r2) = tokio::join!(t.post(&a, "/accounting/settlements", pay("6000", "6000", "c")), t.post(&a, "/accounting/settlements", pay("6000", "6000", "d")));
    let mut s = [r1.status, r2.status]; s.sort_unstable();
    assert_eq!((s[0], s[1] >= 400), (201, true), "the rest is paid once: {} {}", r1.body, r2.body);
    assert_eq!(t.get(&a, &format!("/accounting/invoices/{i}")).await.ok()["settled"], "10000");
    assert!(t.get(&a, &format!("/accounting/settlements/{}/pdf", x["id"].as_str().unwrap())).await.bytes.starts_with(b"%PDF"));
    // An advance, partly used for a later invoice, the rest refunded.
    let adv = t.post(&a, "/accounting/settlements", json!({"kind": "receipt", "partyType": "candidates", "partyId": who, "date": today(0), "accountId": cash, "currency": "NPR", "amount": "5000", "method": "cash", "purpose": "advance"})).await.id();
    let i2 = inv("3000").await;
    t.post(&a, &format!("/accounting/settlements/{adv}/allocate"), json!({"date": today(0), "allocations": [{"invoiceId": i2, "amount": "3000"}]})).await.ok();
    let back = |n: &str| json!({"amount": n, "date": today(0), "accountId": cash, "method": "cash", "reason": "Not needed"});
    assert_eq!(t.post(&a, &format!("/accounting/settlements/{adv}/refund"), back("2001")).await.status, 422);
    t.post(&a, &format!("/accounting/settlements/{adv}/refund"), back("2000")).await.ok();
    let q = format!("from={}&to={}", today(-1), today(1));
    let tb = t.get(&a, &format!("/reports/trial-balance?{q}")).await.ok();
    let s = total(&tb);
    assert_eq!((&s["debit"], &s["cd"]), (&s["credit"], &s["cc"]), "{s}");
    let pl = t.get(&a, &format!("/reports/party-ledger?{q}&partyType=candidates&partyId={who}")).await.ok();
    assert!(pl["rows"].as_array().unwrap().len() >= 4, "{pl}");
    let bs = t.get(&a, &format!("/reports/balance-sheet?{q}")).await.ok();
    assert!(!bs["notes"].to_string().contains("differ"), "{}", bs["notes"]);
    for r in ["daybook", "general-ledger", "cash-book", "bank-book", "profit-loss", "cash-flow", "party-balances", "receivables-ageing", "payables-ageing", "tax-summary", "budget", "cost-centres", "receipts-payments", "pipeline", "demand-fulfilment", "recruiters", "deployments"] {
        let who = if ["pipeline", "demand-fulfilment", "recruiters", "deployments"].contains(&r) { &m } else { &a };
        for lang in ["en", "ne"] { let x = t.get(who, &format!("/reports/{r}?{q}&lang={lang}&accountId={cash}")).await; assert!(x.status == 200, "{r}: {}", x.body); }
    }
    erp_api::jobs::ledger_check(&t.app).await.unwrap();
}
#[tokio::test(flavor = "multi_thread")]
async fn locked_periods_and_closed_years_take_no_entries() {
    let t = t().await;
    let (a, b) = (t.demo("accountant").await, approver(&t, "closer").await);
    let y = t.post(&a, "/accounting/fiscal-years", json!({"startsOn": "2022-07-17", "calendar": "bs"})).await.id();
    let years = t.get(&a, "/accounting/fiscal-years").await.ok();
    let year = years["items"].as_array().unwrap().iter().find(|x| x["id"] == y.to_string()).unwrap().clone();
    assert_eq!((year["ends_on"].as_str(), year["periods"].as_array().unwrap().len()), (Some("2023-07-16"), 12));
    let mut v = journal(&t, a.org, "700").await; v["date"] = json!("2022-08-01"); v["lines"][0]["accountId"] = json!(acc(&t, a.org, "5400").await);
    let post = async |v: Value| { let id = t.post(&a, "/accounting/vouchers", v).await.id(); t.post(&a, &format!("/accounting/vouchers/{id}/submit"), Value::Null).await.ok(); t.post(&b, &format!("/accounting/vouchers/{id}/decision"), json!({"approve": true})).await.ok(); (id, t.post(&a, &format!("/accounting/vouchers/{id}/post"), Value::Null).await) };
    post(v.clone()).await.1.ok();
    let first = year["periods"][0]["id"].as_str().unwrap().to_string();
    t.post(&a, &format!("/accounting/periods/{first}/lock"), json!({"locked": true})).await.ok();
    let (late, r) = post(v.clone()).await;
    assert_eq!(r.status, 409, "{}", r.body);
    t.post(&a, &format!("/accounting/vouchers/{late}/cancel"), json!({"reason": "Period locked"})).await.ok();
    t.post(&a, &format!("/accounting/fiscal-years/{y}/close"), Value::Null).await.ok();
    let (late, r) = { let mut v = v.clone(); v["date"] = json!("2023-01-01"); post(v).await };
    assert_eq!(r.status, 409);
    t.post(&a, &format!("/accounting/vouchers/{late}/cancel"), json!({"reason": "Year closed"})).await.ok();
    let kept: String = t.one("select sum(l.debit - l.credit)::text from voucher_lines l join accounts c on c.id = l.account_id join vouchers v on v.id = l.voucher_id where c.role = 'retained_earnings' and v.type = 'closing'").await;
    assert_eq!(kept.parse::<f64>().unwrap(), 700.0);
    t.post(&a, &format!("/accounting/fiscal-years/{y}/reopen"), json!({"reason": "Late invoice"})).await.ok();
    t.post(&a, &format!("/accounting/fiscal-years/{y}/close"), Value::Null).await.ok();
}
#[tokio::test(flavor = "multi_thread")]
async fn bank_lines_are_matched_only_when_certain() {
    let t = t().await;
    let (a, m) = (t.demo("accountant").await, t.demo("manager").await);
    let bank = acc(&t, a.org, "1210").await;
    let who = t.candidate(&m).await;
    for (n, r) in [("1234.50", "TX-77"), ("888", "TX-1"), ("888", "TX-2")] { t.post(&a, "/accounting/settlements", json!({"kind": "receipt", "partyType": "candidates", "partyId": who, "date": today(0), "accountId": bank, "currency": "NPR", "amount": n, "method": "bank_transfer", "reference": r, "purpose": "advance"})).await.ok(); }
    let csv = format!("Date,Description,Reference,Debit,Credit\n{0},Deposit,TX-77,,\"1,234.50\"\n{0},Deposit,,,888\n{0},Charges,,25,\n", today(0));
    let s = t.post(&a, "/accounting/bank/statements", json!({"accountId": bank, "name": format!("Statement {}", unique()), "csv": csv})).await.ok();
    assert_eq!((&s["lines"], &s["matched"]), (&json!(3), &json!(1)), "two deposits of 888 are ambiguous");
    assert_eq!(t.post(&a, "/accounting/bank/statements", json!({"accountId": bank, "name": "Again", "csv": csv})).await.status, 409, "the same file twice");
    let one = t.get(&a, &format!("/accounting/bank/statements/{}", s["id"].as_str().unwrap())).await.ok();
    let (line, entry) = (one["lines"][1]["id"].as_str().unwrap(), one["unmatched"].as_array().unwrap().iter().find(|x| x["amount"] == "888").unwrap()["id"].clone());
    t.post(&a, &format!("/accounting/bank/lines/{line}/match"), json!({"voucherLineId": entry})).await.ok();
    t.delete(&a, &format!("/accounting/bank/lines/{line}/match")).await.ok();
}
#[tokio::test(flavor = "multi_thread")]
async fn posting_rules_keep_their_history() {
    let t = t().await;
    let a = t.demo("accountant").await;
    let rules = t.get(&a, "/accounting/posting-rules").await.ok();
    assert!(rules["items"].as_array().unwrap().len() >= 5);
    assert_eq!(t.post(&a, "/accounting/posting-rules", json!({"event": "receipt_advance", "debitAccount": "1110", "creditAccount": "9999", "narration": "x"})).await.status, 422);
    t.post(&a, "/accounting/posting-rules", json!({"event": "receipt_advance", "debitAccount": "1110", "creditAccount": "2120", "narration": "Advance from a candidate"})).await.ok();
    assert_eq!(t.one::<i64>("select count(*) from posting_rules r join organizations o on o.id = r.org_id where event = 'receipt_advance' and o.slug <> 'other'").await, 2, "the old version is kept");
}
