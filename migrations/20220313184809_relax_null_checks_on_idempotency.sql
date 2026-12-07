-- 放宽非空约束，允许请求刚开始处理时先插入占位行（借助唯一键行锁协调并发重复提交），处理完毕后再回填响应
ALTER TABLE idempotency ALTER COLUMN response_status_code DROP NOT NULL;
ALTER TABLE idempotency ALTER COLUMN response_body DROP NOT NULL;
ALTER TABLE idempotency ALTER COLUMN response_headers DROP NOT NULL;
