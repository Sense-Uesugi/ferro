// Sorting with a function that compares: numbers, then records by a key
// that repeats, with equal ones left in order.
package main

import (
	"cmp"
	"fmt"
	"slices"
)

type rec struct{ key, id int }

func next(seed int) int { return (seed*1103515245 + 12345) % 2147483648 }

func main() {
	n := 400000
	seed := 42
	var nums []int
	var recs []rec
	for i := 0; i < n; i++ {
		seed = next(seed)
		nums = append(nums, seed)
		recs = append(recs, rec{seed / 65536 % 1000, i})
	}
	// Where equal numbers go can't be seen.
	slices.SortFunc(nums, func(a, b int) int { return cmp.Compare(a, b) })
	slices.SortStableFunc(recs, func(a, b rec) int { return cmp.Compare(a.key, b.key) })

	sum := 0
	for i := 0; i < n; i++ {
		sum = (sum*31 + nums[i] + recs[i].id) % 1000000007
	}
	fmt.Println(sum)
}
