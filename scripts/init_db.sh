#!/usr/bin/env bash
set -euo pipefail

# 可按需设置 DEBUG=1 开启命令追踪
if [[ "${DEBUG:-0}" == "1" ]]; then
  set -x
fi

DB_USER="${POSTGRES_USER:=postgres}"
DB_PASSWORD="${POSTGRES_PASSWORD:=password}"
DB_NAME="${POSTGRES_DB:=newsletter}"
DB_PORT="${POSTGRES_PORT:=5432}"
DB_HOST="${POSTGRES_HOST:=127.0.0.1}"
CONTAINER_NAME="${POSTGRES_CONTAINER_NAME:=zero2prod_postgres}"
POSTGRES_IMAGE="${POSTGRES_IMAGE:=postgres:15}"

usage() {
  cat <<EOF
用法: $0 [命令]

命令:
  init   (默认) 启动或复用 PostgreSQL 容器并执行数据库创建与迁移
  clean  停止并干净删除 ${CONTAINER_NAME} 容器及其关联匿名数据卷（别名: down, rm）
  reset  先执行 clean 彻底清理旧容器与数据卷，再执行 init 重新初始化
  help   显示本帮助信息（别名: -h, --help）

常用环境变量:
  SKIP_DOCKER=true            跳过 Docker 容器管理，仅执行 sqlx 建库与迁移（适用于 CI 或 docker compose）
  POSTGRES_USER               数据库用户名（默认: postgres）
  POSTGRES_PASSWORD           数据库密码（默认: password）
  POSTGRES_DB                 数据库名称（默认: newsletter）
  POSTGRES_PORT               宿主机映射端口（默认: 5432）
  POSTGRES_HOST               数据库主机地址（默认: 127.0.0.1）
  POSTGRES_CONTAINER_NAME     容器名称（默认: zero2prod_postgres）
  DEBUG=1                     开启 bash 详细命令追踪（set -x）
EOF
}

require_docker() {
  if ! command -v docker >/dev/null 2>&1; then
    echo >&2 "Error: 未检测到 docker，请先安装 Docker（或设置 SKIP_DOCKER=true 使用外部数据库）。"
    exit 1
  fi
}

require_sqlx() {
  if ! command -v sqlx >/dev/null 2>&1; then
    echo >&2 "Error: 未检测到 sqlx-cli，请先安装："
    echo >&2 "    cargo install --version='~0.8' sqlx-cli --no-default-features --features rustls,postgres"
    exit 1
  fi
}

find_container() {
  docker ps -a --filter "name=^/${CONTAINER_NAME}$" --format '{{.ID}}'
}

wait_for_postgres() {
  local max_retries=30
  local i
  for ((i = 1; i <= max_retries; i++)); do
    if [[ "$(docker inspect -f '{{.State.Running}}' "${CONTAINER_NAME}" 2>/dev/null || echo false)" != "true" ]]; then
      echo >&2 "Error: 容器 ${CONTAINER_NAME} 未处于运行状态，最近日志如下："
      docker logs --tail 30 "${CONTAINER_NAME}" >&2 || true
      exit 1
    fi

    if docker exec "${CONTAINER_NAME}" pg_isready -h 127.0.0.1 -p 5432 -U "${DB_USER}" -d "${DB_NAME}" >/dev/null 2>&1; then
      return 0
    fi

    echo >&2 "Postgres 尚未就绪（${i}/${max_retries}），等待 1 秒..."
    sleep 1
  done

  echo >&2 "Error: 等待 Postgres 就绪超时，最近日志如下："
  docker logs --tail 30 "${CONTAINER_NAME}" >&2 || true
  exit 1
}

ensure_container() {
  require_docker
  local container_id
  container_id="$(find_container)"

  if [[ -z "${container_id}" ]]; then
    echo >&2 "正在创建并启动 PostgreSQL 容器 ${CONTAINER_NAME}（镜像: ${POSTGRES_IMAGE}，端口: ${DB_PORT}）..."
    docker run \
      --env POSTGRES_USER="${DB_USER}" \
      --env POSTGRES_PASSWORD="${DB_PASSWORD}" \
      --env POSTGRES_DB="${DB_NAME}" \
      --health-cmd="pg_isready -h 127.0.0.1 -p 5432 -U ${DB_USER} -d ${DB_NAME} || exit 1" \
      --health-interval=1s \
      --health-timeout=5s \
      --health-retries=15 \
      --publish "${DB_PORT}:5432" \
      --detach \
      --name "${CONTAINER_NAME}" \
      "${POSTGRES_IMAGE}" -N 1000 >/dev/null
  else
    local is_running
    is_running="$(docker inspect -f '{{.State.Running}}' "${CONTAINER_NAME}")"
    if [[ "${is_running}" == "true" ]]; then
      echo >&2 "检测到运行中的容器 ${CONTAINER_NAME}，直接复用并执行迁移（如需清空重建请运行：$0 reset）。"
    else
      echo >&2 "检测到已停止的容器 ${CONTAINER_NAME}，正在重新启动..."
      docker start "${CONTAINER_NAME}" >/dev/null
    fi
  fi

  wait_for_postgres
}

clean_container() {
  require_docker
  local container_id
  container_id="$(find_container)"

  if [[ -z "${container_id}" ]]; then
    echo >&2 "未检测到容器 ${CONTAINER_NAME}，无需清理。"
    return 0
  fi

  echo >&2 "正在停止并干净删除容器 ${CONTAINER_NAME}（含关联匿名数据卷）..."
  docker rm -fv "${CONTAINER_NAME}" >/dev/null
  echo >&2 "容器 ${CONTAINER_NAME} 及其数据卷已清理完成。"
}

run_migrations() {
  require_sqlx
  echo >&2 "Postgres 已在 ${DB_HOST}:${DB_PORT} 就绪，开始执行数据库创建与迁移..."

  export DATABASE_URL="postgres://${DB_USER}:${DB_PASSWORD}@${DB_HOST}:${DB_PORT}/${DB_NAME}"
  sqlx database create
  sqlx migrate run

  echo >&2 "Postgres 迁移完成，可以运行 cargo test / cargo run！"
}

init_db() {
  # 提前检查 sqlx，避免拉起容器后才发现缺少 sqlx-cli
  require_sqlx

  # 设置 SKIP_DOCKER=true 时跳过启动容器（适用于 CI 或已用 docker compose 启动数据库的场景）
  if [[ -z "${SKIP_DOCKER:-}" ]]; then
    ensure_container
  fi

  run_migrations
}

COMMAND="${1:-init}"

case "${COMMAND}" in
  init)
    init_db
    ;;
  clean|down|rm)
    clean_container
    ;;
  reset)
    if [[ -n "${SKIP_DOCKER:-}" ]]; then
      echo >&2 "Error: reset 需要重建 Docker 容器，不能与 SKIP_DOCKER=true 同时使用。"
      exit 1
    fi
    require_sqlx
    clean_container
    init_db
    ;;
  help|-h|--help)
    usage
    ;;
  *)
    echo >&2 "Error: 未知命令 '${COMMAND}'。"
    echo >&2 ""
    usage >&2
    exit 1
    ;;
esac
