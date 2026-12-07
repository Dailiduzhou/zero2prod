-- 创建订阅确认 Token 表，外键关联 subscriptions.id
CREATE TABLE subscription_tokens(
    subscription_token TEXT NOT NULL,
    subscriber_id uuid NOT NULL REFERENCES subscriptions (id),
    PRIMARY KEY (subscription_token)
);
