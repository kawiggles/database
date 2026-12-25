#!/bin/bash

first_names=("Kevin" "Steve" "Johan" "Justin" "Kyle" "Alex" "Kindra" "Mikayla" "Amy" "Andrea" "Sarah" "Hannah")
last_names=("Smith" "Johnson" "Williams" "Brown" "Jones" "Garcia" "Miller" "Davis" "Martinez" "Anderson" "Person")

psql -h localhost -c "CREATE TABLE users (id uint PRIMARY KEY, first string, last string, active bool);"

for i in {1..100}; do
    first="${first_names[RANDOM % ${#first_names[@]}]}"
    last="${last_names[RANDOM % ${#last_names[@]}]}"

    psql -h localhost -c "INSERT INTO users (id, first, last, active) VALUES ($i, '$first', '$last', true);"
done
