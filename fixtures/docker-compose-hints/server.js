const app = require('express')();

app.get('/healthz', (req, res) => res.send('ok'));

app.listen(process.env.PORT || 3000);
