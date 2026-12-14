pub mod admin_gate_ratchet;
pub mod im;
pub mod im_directory;
pub mod im_event;
pub mod im_friends;
pub mod im_groups;
pub mod im_location;
pub mod im_service;
pub mod mail;
pub mod models;
pub mod notification;
pub mod notification_batch;
pub mod notification_digest;
pub mod notification_group;
pub mod notification_provider;
pub mod notification_push_config;
pub mod notification_template_extra;
pub mod notification_webhook;
pub mod openapi;
pub mod web_push;

#[cfg(test)]
mod tests {
    // crate 级别的模块可达性测试

    #[test]
    fn test_crate_openapi_doc_compiles() {
        use utoipa::OpenApi;
        let doc = crate::openapi::CommunicationApiDoc::openapi();
        let json = serde_json::to_value(&doc).expect("openapi must serialize");
        assert_eq!(json["info"]["title"], "TOPEMS Communication API");
    }

    #[test]
    fn test_models_helpers_reachable() {
        assert_eq!(crate::models::normalize_email("  A@B.COM  "), "a@b.com");
        assert!(crate::models::is_valid_notification_type("urgent"));
        assert_eq!(crate::models::clamp_priority(99), 10);
    }

    #[test]
    fn test_notification_helpers_reachable() {
        use crate::notification::{classify_notification_priority, NotificationPriority};
        assert_eq!(
            classify_notification_priority("critical"),
            NotificationPriority::Urgent
        );
    }

    #[test]
    fn test_mail_helpers_reachable() {
        assert!(crate::mail::validate_email("a@b.com"));
        assert_eq!(crate::mail::extract_email_name("a@b.com"), "a");
    }

    #[test]
    fn test_im_location_helpers_reachable() {
        assert!(crate::im_location::is_within_geofence(
            30.0, 120.0, 30.0, 120.0, 1.0
        ));
    }
}
