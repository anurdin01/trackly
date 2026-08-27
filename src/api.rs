pub fn object_path(employee_id: &str, date: &str, filename: &str) -> String {
    format!("reports/{employee_id}/{date}/{filename}")
}
