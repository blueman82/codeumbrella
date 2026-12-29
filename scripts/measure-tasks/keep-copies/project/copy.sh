to=$1
shift
for file in "$@"; do
  cp -- "$file" "$to/"
done
