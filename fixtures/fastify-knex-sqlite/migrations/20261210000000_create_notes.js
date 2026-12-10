exports.up = (knex) => knex.schema.createTable('notes', (t) => {
  t.increments('id');
  t.string('body');
});

exports.down = (knex) => knex.schema.dropTable('notes');
