#!/bin/sh
set -e
rm -rf out && mkdir out
javac -d out src/shop/*.java test/shop/*.java
java -cp out shop.PaymentHandlerTest
