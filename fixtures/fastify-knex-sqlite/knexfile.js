module.exports = {
  client: 'better-sqlite3',
  connection: { filename: process.env.SQLITE_PATH || './data/notes.sqlite' },
  useNullAsDefault: true,
  migrations: { directory: './migrations' },
};
