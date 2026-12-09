# {{name}}: PostgreSQL in Docker (compose.yaml), the app on this machine (Node.js 22).
.PHONY: run test db-up db-down db-reset

run: db-up ## Start the database, then the app on http://localhost:3000
	npm install
	npm start

test: db-up ## Start the database, then run the tests
	npm install
	npm test

db-up: ## Start PostgreSQL and wait until it is ready
	docker compose up -d --wait

db-down: ## Stop PostgreSQL; its data stays in its volume
	docker compose down

db-reset: ## Stop PostgreSQL and delete its data
	docker compose down -v
