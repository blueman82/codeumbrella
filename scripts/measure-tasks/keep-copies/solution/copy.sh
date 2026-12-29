to=$1
shift
for file in "$@"; do
  name=${file##*/}
  if [ -e "$to/$name" ]; then
    n=1
    while [ -e "$to/$name.$n" ]; do n=$((n + 1)); done
    mv -- "$to/$name" "$to/$name.$n"
  fi
  cp -- "$file" "$to/$name"
done
