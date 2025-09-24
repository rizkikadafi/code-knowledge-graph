package com.example

import com.example.foo.Foo

import org.slf4j.Logger
import org.slf4j.LoggerFactory

val logger: Logger = LoggerFactory.getLogger(Main::class.java)

fun main() {
    val foo = Foo()
    
    foo.foo()
    foo.companionFoo()
    foo.baz()

    logger.info("Hello, World!")
}