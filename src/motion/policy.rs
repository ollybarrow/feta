use serde_json::Value;
// Repairs may change key values and drive coefficients. They must never
// quietly relax a test, change geometry, move a pivot or remove a joint.
pub(super) fn policy(plan: &Value) -> Value {
    let mut policy = plan.clone();
    if let Some(js) = policy["joints"].as_array_mut() {
        for j in js {
            if let Some(keys) = j.get_mut("keys").and_then(Value::as_array_mut) {
                for key in keys {
                    if let Some(v) = key.get_mut(1) {
                        *v = Value::Null;
                    }
                }
            }
            if let Some(d) = j.get_mut("drive").and_then(Value::as_object_mut) {
                d.remove("ratio");
                d.remove("offset");
            }
        }
    }
    policy
}
