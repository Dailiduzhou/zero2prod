-- 第一步（零停机迁移）：先新增可空列，避免老版本代码插入时因缺少列而报错
ALTER TABLE subscriptions ADD COLUMN status TEXT NULL;
