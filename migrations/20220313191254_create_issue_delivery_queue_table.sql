-- 创建事务型发件箱队列（Transactional Outbox），由后台 Worker 通过 FOR UPDATE SKIP LOCKED 异步消费
CREATE TABLE issue_delivery_queue (
    newsletter_issue_id uuid NOT NULL REFERENCES newsletter_issues (newsletter_issue_id),
    subscriber_email TEXT NOT NULL,
    PRIMARY KEY(newsletter_issue_id, subscriber_email)
);
