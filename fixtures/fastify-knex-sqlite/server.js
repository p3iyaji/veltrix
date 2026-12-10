const fastify = require('fastify')();
const knex = require('knex')(require('./knexfile'));

fastify.get('/health', async () => ({ ok: true }));
fastify.get('/notes', async () => knex('notes').select());

const port = process.env.PORT || 3000;
fastify.listen({ port: Number(port), host: '0.0.0.0' });
