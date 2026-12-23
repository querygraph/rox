'use strict'

const {install} = require('./core/editor')
const adapter = require('./adapter')

module.exports = {activate: context => install(context, adapter)}
