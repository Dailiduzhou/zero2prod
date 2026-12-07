#!/usr/bin/env bash
set -x
set -eo pipefail

RUNNING_CONTAINER=$(docker ps --filter 'name=zero2prod_redis' --format '{{.ID}}')
if [[ -n $RUNNING_CONTAINER ]]; then
  echo >&2 "检测到已有 zero2prod_redis 容器正在运行，如需重建请先执行："
  echo >&2 "    docker rm -f ${RUNNING_CONTAINER}"
  exit 1
fi

docker run \
  -p "6379:6379" \
  -d \
  --name "zero2prod_redis" \
  redis:7

>&2 echo "Redis 已在端口 6379 就绪！"
