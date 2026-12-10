const express = require('express');
const { PrismaClient } = require('@prisma/client');

const app = express();
const prisma = new PrismaClient();

app.get('/health', (req, res) => res.json({ ok: true }));
app.get('/orders', async (req, res) => res.json(await prisma.order.findMany()));

app.listen(process.env.PORT || 3000);
