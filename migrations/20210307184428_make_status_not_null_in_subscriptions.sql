-- 第二步（零停机迁移）：在同一个事务内回填历史数据，再收紧为 NOT NULL 约束
BEGIN;
    UPDATE subscriptions
        SET status = 'confirmed'
        WHERE status IS NULL;
    ALTER TABLE subscriptions ALTER COLUMN status SET NOT NULL;
COMMIT;
